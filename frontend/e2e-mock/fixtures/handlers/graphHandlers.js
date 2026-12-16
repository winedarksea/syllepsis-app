// graph_analysis for the Graph and Timeline modes. Notes are laid out on a ring by first
// category (one cluster per category, plus "Uncategorized"), with a deterministic jitter so
// screenshots are stable run to run.

const MILLISECONDS_PER_DAY = 24 * 60 * 60 * 1000;
const RING_CENTRE = 0.5;
const RING_RADIUS = 0.33;
const JITTER_SPREAD = 0.14;
const JITTER_PRIME_X = 37;
const JITTER_MODULUS_X = 11;
const JITTER_PRIME_Y = 53;
const JITTER_MODULUS_Y = 13;
const TIMELINE_EDGE_MARGIN = 0.02;
const TIMELINE_LANE_TOP = 0.15;
const TIMELINE_LANE_SPAN = 0.7;
const SAME_CLUSTER_BASE_SIMILARITY = 0.62;
const CROSS_CLUSTER_BASE_SIMILARITY = 0.3;
const SIMILARITY_VARIATION_STEP = 0.05;
const CROSS_SIMILARITY_VARIATION_STEP = 0.04;
const SIMILARITY_VARIATION_PERIOD = 5;
const CROSS_SIMILARITY_VARIATION_PERIOD = 7;
const SEMANTIC_EDGE_THRESHOLD = 0.42;
const TIMELINE_TICK_COUNT = 4;

/** Like core's GraphAnalysisNode.body_first_line: the body's first non-empty line, as plain text. */
// Mirrors graph_analysis/nodes.rs: core sends "(untitled)" in place of an empty title.
function graphNodeTitleLikeCore(title) {
  return title.trim() ? title : '(untitled)';
}

function bodyFirstLine(body) {
  const firstLine = (body || '').split('\n').find((line) => line.trim()) || '';
  return firstLine.replace(/^[#>\-*\s]+/, '').trim();
}

const clamp = (value, low, high) => Math.min(high, Math.max(low, value));
const jitter = (index, prime, modulus) => ((index * prime) % modulus) / modulus - 0.5;

function timelineWindow(notes) {
  const createdTimes = notes.map((note) => Date.parse(note.metadata.dates.created));
  const startMs = Math.min(...createdTimes);
  const endMs = Math.max(startMs + MILLISECONDS_PER_DAY, Math.max(...createdTimes));
  return { startMs, endMs };
}

function timelineTicks({ startMs, endMs }) {
  return Array.from({ length: TIMELINE_TICK_COUNT }, (_, index) => {
    const x = index / (TIMELINE_TICK_COUNT - 1);
    const atMs = startMs + x * (endMs - startMs);
    const label = new Date(atMs).toLocaleDateString('en-US', { month: 'short', day: 'numeric', timeZone: 'UTC' });
    return { at_ms: atMs, label, x };
  });
}

/** Like core's graph_analysis::edges::prior_edges: one edge per note placed after another note
 *  in the corpus (source = the follower, target = its prior); category priors draw no edge. */
export function buildPriorEdges(notes) {
  const presentNoteIds = new Set(notes.map((note) => note.id));
  return notes
    .filter((note) => presentNoteIds.has(note.prior?.target?.note))
    .map((note) => ({ source: note.id, target: note.prior.target.note }));
}

/** Like core's graph_analysis::edges::link_edges: one edge per pair where either note links to the other. */
export function buildLinkEdges(notes) {
  const edges = [];
  notes.forEach((note, index) => {
    notes.slice(index + 1).forEach((other) => {
      const links = (from, to) => from.body.includes(`syllepsis://note/${to.id})`) || from.body.includes(`syllepsis://note/${to.id}#`);
      if (links(note, other)) edges.push({ source: note.id, target: other.id });
      else if (links(other, note)) edges.push({ source: other.id, target: note.id });
    });
  });
  return edges;
}

export function buildGraphAnalysis(book, mode) {
  const { categories, notes } = book;
  const clusterCount = categories.length + 1;
  const clusterOf = (note) => {
    const index = categories.findIndex((category) => category.name === note.categories[0]);
    return index >= 0 ? index : categories.length;
  };
  const window = timelineWindow(notes);
  const nodes = notes.map((note, index) => {
    const clusterId = clusterOf(note);
    const angle = (clusterId / clusterCount) * Math.PI * 2;
    const created = note.metadata.dates.created;
    const timelineFraction = (Date.parse(created) - window.startMs) / (window.endMs - window.startMs);
    return {
      id: note.id, type: note.type, title: graphNodeTitleLikeCore(note.title), summary: note.summary, body_first_line: bodyFirstLine(note.body),
      categories: note.categories,
      status: note.metadata.status, classification: note.metadata.classification.kind,
      priority: note.metadata.classification.priority, starred: note.metadata.classification.starred,
      created, updated: note.metadata.dates.updated,
      x: mode === 'timeline'
        ? clamp(timelineFraction, TIMELINE_EDGE_MARGIN, 1 - TIMELINE_EDGE_MARGIN)
        : RING_CENTRE + Math.cos(angle) * RING_RADIUS + jitter(index, JITTER_PRIME_X, JITTER_MODULUS_X) * JITTER_SPREAD,
      y: mode === 'timeline'
        ? TIMELINE_LANE_TOP + (clusterId / clusterCount) * TIMELINE_LANE_SPAN
        : RING_CENTRE + Math.sin(angle) * RING_RADIUS + jitter(index, JITTER_PRIME_Y, JITTER_MODULUS_Y) * JITTER_SPREAD,
      cluster_id: clusterId, outlier: false, no_semantic_signal: false,
      timeline_date: mode === 'timeline'
        ? { at_ms: Date.parse(created), source_field: 'created', used_fallback: false, date_only: false } : undefined,
    };
  });
  const clusterLabels = [...categories.map((category) => category.long_name), 'Uncategorized'];
  const clusters = clusterLabels
    .map((label, id) => ({ id, label, node_count: nodes.filter((node) => node.cluster_id === id).length }))
    .filter((cluster) => cluster.node_count);

  const semanticEdges = [];
  for (let left = 0; left < nodes.length; left++) {
    for (let right = left + 1; right < nodes.length; right++) {
      const similarity = nodes[left].cluster_id === nodes[right].cluster_id
        ? SAME_CLUSTER_BASE_SIMILARITY + ((left + right) % SIMILARITY_VARIATION_PERIOD) * SIMILARITY_VARIATION_STEP
        : CROSS_CLUSTER_BASE_SIMILARITY + ((left * right) % CROSS_SIMILARITY_VARIATION_PERIOD) * CROSS_SIMILARITY_VARIATION_STEP;
      if (similarity > SEMANTIC_EDGE_THRESHOLD) semanticEdges.push({ source: nodes[left].id, target: nodes[right].id, similarity });
    }
  }
  const priorEdges = buildPriorEdges(notes);

  return {
    mode, nodes, clusters, semantic_edges: semanticEdges, prior_edges: priorEdges, link_edges: buildLinkEdges(notes),
    provider: { id: 'embeddinggemma-2', semantic: true },
    summary: {
      note_count: nodes.length, embedded_note_count: nodes.length, cluster_count: clusters.length,
      outlier_count: 0, no_signal_count: 0, semantic_edge_candidate_count: semanticEdges.length,
    },
    timeline: mode === 'timeline'
      ? {
        start_ms: window.startMs, end_ms: window.endMs, focus_start_x: 0, focus_end_x: 1, granularity: 'week',
        undated_count: 0, bucket_count: TIMELINE_TICK_COUNT - 1, ticks: timelineTicks(window),
      }
      : undefined,
  };
}

export function graphHandlers(state) {
  return {
    graph_analysis: ({ request }) => buildGraphAnalysis(state.book(), request.mode),
  };
}
