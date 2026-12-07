// TypeScript mirrors of syllepsis-core Rust types. Keep in sync with the Rust structs.
// Future: replace with tauri-specta generated bindings.

export type ObjectType =
  | 'note' | 'commentary' | 'table' | 'picture' | 'drawing';

export type PriorKind =
  | 'new_paragraph'
  | 'same_paragraph'
  | 'indented_new_paragraph'
  | 'bullet_point'
  | 'numbered_list';

export type PriorRef =
  | { note: string }
  | { category: string };

export interface PriorEdge {
  target: PriorRef;
  kind: PriorKind;
}

export type ClassificationKind =
  | 'note' | 'qa' | 'reference' | 'quote' | 'code' | 'todo' | 'idea'
  | 'hypothesis' | 'factual_claim' | 'rule_or_requirement' | 'principle'
  | 'preference' | 'procedure' | 'context' | 'analysis_or_interpretation'
  | 'narrative';

export type Basis =
  | 'science_and_data' | 'regulation_or_standard' | 'logic_and_reasoning'
  | 'tradition_and_culture' | 'established_lore_or_fiction' | 'lived_experience'
  | 'personal_preference' | 'none';

export type Checkability =
  | 'objectively_checkable' | 'partly_judgment_based' | 'subjective_or_personal' | 'none';

export type Stability = 'settled' | 'evolving' | 'tentative';
export type Priority = 'standard' | 'important' | 'core';
export type LockMode = 'none' | 'unlock_delay' | 'fact_check_gate';
export type NoteStatus = 'open' | 'active' | 'needs_clarification' | 'deferred' | 'cancelled' | 'done';
export type NoteVisibility = 'active' | 'archived' | 'trash' | 'hidden';
export type CommentaryKind = 'proposal' | 'fact_check' | 'critique' | 'comment' | 'footnote';
export type CommentaryStatus = 'locked' | 'open' | 'merged' | 'dismissed' | 'pinned';
export type CommentarySource = 'ai' | 'user';
export type CommentaryTargetField = 'body' | 'summary' | 'categories';

export interface Classification {
  kind: ClassificationKind;
  basis: Basis;
  checkability: Checkability;
  stability: Stability;
  priority: Priority;
  starred: boolean;
  stylistic_elements: string[];
}

export interface FlexDate {
  date?: string;
  relative_to?: string;
  relative_days?: number;
  reminder?: boolean;
}

export interface DateMetadata {
  created: string;
  updated: string;
  scheduled?: FlexDate;
  started?: FlexDate;
  due?: FlexDate;
  completed?: FlexDate;
}

export interface Authorship {
  created_by?: string;
  edited_by?: string[];
  ownership?: string;
  ai_generated?: boolean;
}

export interface ForkInfo {
  forked_from: string;
  forked_at: string;
}

export interface Lifecycle {
  /** Not shown in the main UI / default views / exports. */
  hidden?: boolean;
  /** Excluded from search + RAG retrieval. */
  exclude_from_search?: boolean;
  /** Added to .gitignore and excluded from the static-site publish. */
  exclude_from_publish?: boolean;
  lock?: LockMode;
  /** When the current `lock` took effect; the unlock delay runs from then at the earliest. */
  lock_set_at?: string;
  /** When a downgrade of `lock` was requested; it takes effect after `privacy.confirmation_delay_hours`. */
  unlock_requested_at?: string;
  /** The weaker mode a pending request lowers `lock` to (absent or 'none' = removal). */
  unlock_request_target?: LockMode;
  archived?: boolean;
  vanish_at?: string;
  marked_for_deletion_at?: string;
  /** Set when the note was merged into another and trashed; links to it follow this id. */
  merged_into?: string;
}

export interface PackMembership {
  packs?: string[];
  pack_version?: string;
  locally_modified?: boolean;
}

export interface Kanban {
  assignee?: string;
  magnitude?: number;
}

export interface Metadata {
  status?: NoteStatus;
  classification: Classification;
  dates: DateMetadata;
  authorship: Authorship;
  fork?: ForkInfo;
  lifecycle?: Lifecycle;
  packs: PackMembership;
  kanban: Kanban;
}

export interface CommentaryMetadata {
  parent_note_id: string;
  kind: CommentaryKind;
  status: CommentaryStatus;
  source: CommentarySource;
  target_field?: CommentaryTargetField | null;
  job_id?: string | null;
  task?: string | null;
  provider?: string | null;
  model?: string | null;
  base_body_sha256?: string | null;
  base_body?: string | null;
  crdt_backend?: string | null;
  base_crdt_snapshot_b64?: string | null;
  fact_check_passed?: boolean | null;
  approves_commentary_id?: string | null;
  /** Why an AI proposal needs review before applying; any warning blocks auto-accept. */
  review_warnings?: CommentaryReviewWarning[];
}

export type CommentaryReviewWarning =
  | 'truncated'
  | 'empty_reply'
  | 'stale_base'
  | 'hidden_comments_reattached';

export interface NoteDto {
  id: string;
  type: ObjectType;
  title: string;
  summary: string;
  body: string;
  categories: string[];
  prior?: PriorEdge;
  location?: string;
  asset?: AssetMetadata;
  commentary?: CommentaryMetadata | null;
  sorted: boolean;
  metadata: Metadata;
  // The body the editor last loaded, sent back on save so the backend can tell a normal save
  // from a stale one (disk changed since load) and merge through the CRDT layer instead of
  // blindly overwriting. Omit for callers that don't track a baseline.
  baseline_body?: string;
  // PIN-locked notes (privacy-security.md "PIN-Locked Notes"): pin_locked mirrors
  // `encryption.is_some()` on the stored note; unlocked is only ever true when the tauri
  // boundary decrypted this specific DTO (a session-unlocked read). summary/body are the
  // real plaintext only when both are true — otherwise they're blanked placeholders.
  pin_locked?: boolean;
  unlocked?: boolean;
  /** The note's categories whose hide_tagged_notes hides it ("Hidden by category X" badge). */
  hidden_by_categories?: string[];
}

export interface CommentarySummary {
  id: string;
  title: string;
  body: string;
  metadata: CommentaryMetadata;
  created: string;
  updated: string;
  /** Still sealed with its PIN-locked note (session locked): body and base text are blank. */
  sealed?: boolean;
}

export interface ApplyCommentaryOptions {
  force_replace?: boolean;
  fact_check_passed?: boolean;
}

export type NoteScreenMode = 'read' | 'edit' | 'source';

export interface NoteNeighborSummary {
  id: string;
  title: string;
  summary: string;
}

export interface NoteNeighbors {
  previous?: NoteNeighborSummary | null;
  next?: NoteNeighborSummary | null;
}

export type NoteTokenCountMethod = 'embedding_tokenizer' | 'shared_tokenizer';

export interface NoteTokenCount {
  count: number;
  method: NoteTokenCountMethod;
  warning: boolean;
}

export interface NoteEmbeddingDetails {
  status: string;
  generated_at_unix_ms?: number | null;
  model_id?: string | null;
  dimensions?: number | null;
  summary_vector?: number[] | null;
  full_note_vector?: number[] | null;
  /** Absent for notes without an embeddable image; otherwise `embedded`, `stale`, `awaiting
   * embedding`, `awaiting asset` or `unembeddable: <reason>`. */
  image_status?: string | null;
  image_vector?: number[] | null;
}

export interface MergeNotesRequest {
  target_note_id: string;
  source_note_ids: string[];
}

// A merge preview "Draft with AI" job (commands::merge_unify_llm). The draft is returned here,
// never stored as commentary.
export interface MergeUnifyJobRequest extends MergeNotesRequest {
  model_override?: ModelRef | null;
}

export interface MergeUnifyJobResult {
  job_id: string;
  target_note_id: string;
  source_note_ids: string[];
  status: QueuedLlmJobStatus;
  draft_body: string | null;
  /** The model stopped at its output limit, so the draft is incomplete. */
  truncated: boolean;
  error: string | null;
}

export type MergeInheritedProtection = 'hidden' | 'exclude_from_search' | 'exclude_from_publish' | 'lock';

export interface MergePrivacyWarning {
  protection: MergeInheritedProtection;
  source_note_id: string;
  source_title: string;
  /** The category the flag comes from; null when it is the source note's own flag or lock. */
  via_category: string | null;
  message: string;
}

export interface MergedPrivacy {
  flags: { hidden: boolean; exclude_from_search: boolean; exclude_from_publish: boolean };
  lock: LockMode;
  warnings: MergePrivacyWarning[];
}

/** A note that follows a merge source and will follow `new_prior` once the source is trashed. */
export interface SuccessorRepoint {
  note_id: string;
  /** Empty when `title_withheld`. */
  note_title: string;
  /** A hidden, search-excluded or PIN-locked successor: show only that a hidden note moves. */
  title_withheld: boolean;
  /** Categories that hide the successor, for "Hidden by category X". */
  hidden_by_categories: string[];
  /** The source it follows today. */
  source_note_id: string;
  new_prior: PriorRef;
}

/** An editable merge preview (`prepare_merge`). `title`, `summary`, `body` and `categories` are
 * proposals; `privacy` and `successor_repoints` are recomputed by core at commit. */
export interface MergeDraft {
  target_note_id: string;
  /** The requested sources, each once, without the target. */
  source_note_ids: string[];
  title: string;
  summary: string;
  body: string;
  categories: string[];
  privacy: MergedPrivacy;
  /** Note id -> content hash of every participant as read for this draft; commit refuses with a
   * conflict if any changed since. */
  base_content_hashes: Record<string, string>;
  successor_repoints: SuccessorRepoint[];
}

/** The draft as the user edited it; `base_content_hashes` must come unchanged from the draft. */
export interface MergeCommitRequest {
  target_note_id: string;
  source_note_ids: string[];
  title: string;
  summary: string;
  body: string;
  categories: string[];
  base_content_hashes: Record<string, string>;
}

/** The merged target, the strictest privacy it took on, and what the follow-through changed. */
export interface MergeNotesResult {
  note: NoteDto;
  privacy: MergedPrivacy;
  /** Sources now in the trash with `merged_into` set. */
  trashed_source_note_ids: string[];
  /** Notes whose stored prior was re-pointed past a source; open editors on them must reload. */
  repositioned_note_ids: string[];
  /** Problems after the target was written (e.g. a source not trashed); the merge succeeded. */
  follow_through_warnings: string[];
}

export interface SplitNoteRequest {
  note_id: string;
  /** UTF-8 byte offset into the stored body (see editor/splitOffset.ts). */
  split_at: number;
  second_title?: string | null;
}

export interface SplitNoteResult {
  first: NoteDto;
  second: NoteDto;
  /** Ordering problems after a split that did happen; the split itself succeeded. */
  placement_warnings: string[];
}

export interface QueuedLlmJobRequest {
  target_note_id: string;
  task: LlmTask;
  model_override?: ModelRef | null;
  style_card_id?: string | null;
  style_overrides?: string | null;
  summary_variant?: SummaryVariant;
  rewrite_mode?: RewriteMode;
  for_proposal_id?: string | null;
}

export type QueuedLlmJobStatus = 'queued' | 'running' | 'complete' | 'failed' | 'cancelled';

export interface QueuedLlmJobResult {
  job_id: string;
  status: QueuedLlmJobStatus;
  target_note_id: string;
  task: LlmTask;
  proposal?: Proposal | null;
  commentary_id?: string | null;
  /** `auto_accept` applied the stored proposal to the note. */
  auto_applied?: boolean;
  error?: string | null;
}

export interface CreateNoteOptions {
  vanishing?: boolean;
  vanish_days?: number;
  classification?: ClassificationKind;
}

export interface AssetMetadata {
  uuid: string;
  media_type: string;
  intrinsic_dimensions: [number, number];
  original_filename: string;
}

export interface Category {
  name: string;
  long_name: string;
  heading_level: number;
  icon?: string;
  parent?: string;
  location?: string;
  region?: SpatialRegion;
  /** The category itself is hidden (sidebar, search facets); its notes stay visible. */
  hidden?: boolean;
  /** Notes tagged with this category (or a subcategory) are hidden from default views. */
  hide_tagged_notes?: boolean;
  /** Notes in this category are excluded from search + RAG retrieval. */
  exclude_from_search?: boolean;
  /** This category and its notes are added to .gitignore and excluded from the publish. */
  exclude_from_publish?: boolean;
}

// ── Spatial worlds & overlays (mirrors syllepsis_core::model::world + ::spatial) ──

export type WorldKind = 'geo' | 'image';

export interface World {
  id: string;
  display_name: string;
  kind: WorldKind;
  backdrop?: string;
  /** Intrinsic backdrop pixel size as [width, height] (image worlds). */
  intrinsic_dimensions?: [number, number];
  tile_source?: string;
}

export interface CreateImageWorldRequest {
  display_name: string;
  backdrop_asset_uuid: string;
}

export interface WorldDeletionImpact {
  note_references: number;
  category_references: number;
  lookup_references: number;
}

export type SpatialRegion =
  | { shape: 'svg_element'; element_id: string }
  | { shape: 'bounding_box'; x: number; y: number; width: number; height: number }
  | { shape: 'polygon'; points: [number, number][] };

export type WorldPoint =
  | { kind: 'geo'; lat: number; lon: number }
  | { kind: 'plane'; x: number; y: number };

export interface ResolvedLocation {
  world: string;
  point: WorldPoint;
}

export interface LookupEntry {
  name: string;
  world: string;
  first: number;
  second: number;
}

export type SpatialTarget =
  | { kind: 'note'; id: string; title: string }
  | { kind: 'category'; name: string };

export interface Pin {
  target: SpatialTarget;
  point: WorldPoint;
}

export interface OverlayRegion {
  category: string;
  region: SpatialRegion;
  anchor: WorldPoint;
}

export interface Overlay {
  world: World;
  pins: Pin[];
  regions: OverlayRegion[];
}

export interface RenderedNote {
  id: string;
  summary: string;
  body: string;
  join: PriorKind;
  list_depth: number;
  indented: boolean;
  numbered: boolean;
  // PIN-locked notes: summary/body are blanked (never ciphertext) whenever this is true. The
  // continuous book view has no session key to decrypt with, so this is always the placeholder —
  // unlike the note-level DTO read paths, there's no unlocked variant here yet.
  pin_locked?: boolean;
}

export type RenderItem =
  | { kind: 'heading'; level: number; text: string; category: string }
  | ({ kind: 'note' } & RenderedNote);

export interface BookInfo {
  name: string;
  path: string;
  /** `_book.md`'s `book_id`; sync events name the book they ran for by it. */
  book_id: string;
  open_warning: BookOpenWarningInfo | null;
  /** Something the open-time sync could not resolve (e.g. two different book PINs). */
  sync_notice?: string | null;
}

export interface TrackedBookInfo {
  name: string;
  path: string;
  available: boolean;
  status?: string;
  git: TrackedBookGitInfo;
  cloud: TrackedBookCloudInfo;
}

export interface TrackedBookGitInfo {
  is_repository: boolean;
  branch?: string | null;
}

export interface TrackedBookCloudInfo {
  active_provider?: string | null;
  active_provider_display_name?: string | null;
  known_provider_ids: string[];
}

export interface BookOpenWarningInfo {
  missing_reserved_files: string[];
  should_offer_create_here: boolean;
}

// ── Cross-book search (mirrors CrossBookNote in search.rs) ──

export interface CrossBookNote {
  book_name: string;
  book_path: string;
  note_id: string;
  title: string;
  summary: string;
}

// ── Search & embeddings (mirrors syllepsis_core::search::results + filter) ──

export interface SearchFilter {
  visibility: NoteVisibility;
  categories: string[];
  updated_after: string | null;
  min_body_len: number | null;
  max_body_len: number | null;
  object_types: ObjectType[];
  classifications: ClassificationKind[];
  starred_only: boolean;
}

export function emptyFilter(): SearchFilter {
  return {
    categories: [],
    visibility: 'active',
    updated_after: null,
    min_body_len: null,
    max_body_len: null,
    object_types: [],
    classifications: [],
    starred_only: false,
  };
}

export interface SearchHit {
  note_id: string;
  title: string;
  summary: string;
  snippet: string;
  categories: string[];
  score: number;
  ranking_signals: SearchRankingSignals;
  object_type: ObjectType;
  classification: ClassificationKind;
  /** ISO timestamp of last update. */
  updated: string;
  starred: boolean;
  /** Body length in Unicode characters. */
  body_len: number;
  status?: NoteStatus;
  archived: boolean;
  marked_for_deletion_at?: string;
}

export interface SearchRankingSignals {
  exact: number;
  bm25: number;
  vector: number;
  total: number;
  /** Raw cosine similarity of the best-matching chunk to the query embedding. */
  vector_similarity: number;
}

export interface FacetCount {
  category: string;
  count: number;
}

export interface SearchResults {
  hits: SearchHit[];
  facets: FacetCount[];
}

export interface RelatedNote {
  note_id: string;
  title: string;
  summary: string;
  categories: string[];
  /** Ranking score (category-upweighted); orders the carousel, not for display. */
  similarity: number;
  /** Plain cosine similarity, shown as "% similar". */
  raw_similarity: number;
  shares_category: boolean;
}

/** Why two notes were paired: close whole-note centroids, or one note's passages or shingles
 * (largely) inside the other. */
export type DuplicateKind = 'near_duplicate' | 'containment';

/** Which note of a pair holds the other; always `mutual` for a near-duplicate. */
export type DuplicatePairDirection = 'a_in_b' | 'b_in_a' | 'mutual';

export interface DuplicatePair {
  a_id: string;
  a_title: string;
  b_id: string;
  b_title: string;
  /** Cosine of the two whole-note centroids (0 when either has none). */
  similarity: number;
  kind: DuplicateKind;
  /** The similarity for a near-duplicate, the containment for a containment; orders the list. */
  score: number;
  direction: DuplicatePairDirection;
}

/** Which note holds the other, relative to the queried note. */
export type OverlapDirection = 'query_in_candidate' | 'candidate_in_query' | 'mutual';

/** A UTF-8 byte range into a note body. */
export interface PassageRange {
  byte_start: number;
  byte_end: number;
}

/** One passage of the queried note matched to one of the candidate: index 0 of `ranges` is the
 * queried note, index 1 the candidate. Only the queried note's passage text is included. */
export interface PassageMatch {
  ranges: [PassageRange, PassageRange];
  query_text: string;
  similarity: number;
}

/** A note's place in the book view. */
export interface BookPosition {
  /** Headings from the top-level chapter down; empty for a loose (sorted but unplaced) note. */
  chapter_path: string[];
  /** 0-based place among all notes of the book view, in reading order. */
  ordinal: number;
}

export interface OverlapCandidate {
  note_id: string;
  title: string;
  /** The larger containment of the two directions, in [0, 1]. */
  score: number;
  direction: OverlapDirection;
  semantic_containment: number;
  lexical_containment: number;
  centroid_similarity: number;
  /** Matched passages, in the queried note's reading order. */
  matches: PassageMatch[];
  /** Null for an unsorted note. */
  query_position: BookPosition | null;
  candidate_position: BookPosition | null;
}

/** One pair of the duplicate review queue: a diagnostics pair (not dismissed, not already linked)
 * with both notes' book positions. */
export interface DuplicateReviewPair extends DuplicatePair {
  /** Null for an unsorted note. */
  a_position: BookPosition | null;
  b_position: BookPosition | null;
  /** The note a Merge keeps: the container of a containment pair, else the longer body. */
  merge_target_id: string;
  /** The note a Link appends "See also" to: the contained or shorter one. */
  link_from_id: string;
}

export interface BlindSpot {
  note_id: string;
  title: string;
  nearest_similarity: number;
}

export interface EmptyNote {
  note_id: string;
  title: string;
}

export type AwaitingEmbeddingReason = 'missing' | 'incompatible' | 'stale';

export interface AwaitingEmbeddingNote {
  note_id: string;
  title: string;
  reason: AwaitingEmbeddingReason;
}

export interface EmbeddingDiagnostics {
  duplicates: DuplicatePair[];
  blind_spots: BlindSpot[];
  empty_notes: EmptyNote[];
  awaiting_embedding: AwaitingEmbeddingNote[];
}

export type GraphMode = 'categories' | 'pillars' | 'communities' | 'density' | 'timeline' | 'kanban';

export type TimelineDateField =
  | 'created'
  | 'updated'
  | 'scheduled'
  | 'started'
  | 'due'
  | 'completed';
export type TimelineGranularity = 'auto' | 'hour' | 'day' | 'month' | 'year';
export type TimelineColorBy = 'category' | 'cluster';
export type KanbanColorBy = 'classification' | 'category' | 'importance';

export interface GraphAnalysisRequest {
  mode: GraphMode;
  automatic_cluster_defaults: boolean;
  umap_neighbors: number;
  kmeans_k: number;
  louvain_resolution: number;
  hdbscan_min_cluster_size: number;
  timeline_primary_date: TimelineDateField;
  timeline_fallback_date: TimelineDateField | null;
  timeline_range_end_date: TimelineDateField | null;
  timeline_granularity: TimelineGranularity;
  timeline_color_by: TimelineColorBy;
}

export interface GraphAnalysisNode {
  id: string;
  type: ObjectType;
  title: string;
  summary: string;
  categories: string[];
  status?: NoteStatus;
  classification: ClassificationKind;
  priority: Priority;
  starred: boolean;
  created: string;
  updated: string;
  started?: string;
  completed?: string;
  x: number;
  y: number;
  cluster_id?: number;
  outlier: boolean;
  no_semantic_signal: boolean;
  timeline_date?: GraphTimelineNodeDate;
  timeline_range?: GraphTimelineNodeRange;
}

export interface GraphTimelineNodeDate {
  at_ms: number;
  source_field: TimelineDateField;
  used_fallback: boolean;
  date_only: boolean;
}

export interface GraphTimelineNodeRange {
  end_date: GraphTimelineNodeDate;
  end_x: number;
  end_before_start: boolean;
}

export interface GraphCluster {
  id: number;
  label: string;
  node_count: number;
}

export interface GraphSemanticEdge {
  source: string;
  target: string;
  similarity: number;
}

export interface GraphPriorEdge {
  source: string;
  target: string;
}

export interface GraphProviderMetadata {
  id: string;
  semantic: boolean;
}

export interface GraphAnalysisSummary {
  note_count: number;
  embedded_note_count: number;
  cluster_count: number;
  outlier_count: number;
  no_signal_count: number;
  semantic_edge_candidate_count: number;
}

export interface GraphTimelineTick {
  at_ms: number;
  label: string;
  x: number;
}

export interface GraphTimelineMeta {
  start_ms: number;
  end_ms: number;
  focus_start_x: number;
  focus_end_x: number;
  granularity: TimelineGranularity;
  ticks: GraphTimelineTick[];
  undated_count: number;
  bucket_count: number;
}

export interface GraphAnalysisResult {
  mode: GraphMode;
  nodes: GraphAnalysisNode[];
  clusters: GraphCluster[];
  semantic_edges: GraphSemanticEdge[];
  prior_edges: GraphPriorEdge[];
  provider: GraphProviderMetadata;
  summary: GraphAnalysisSummary;
  timeline?: GraphTimelineMeta;
}

// ── LLM (mirrors syllepsis_core::llm and syllepsis_core::app::llm) ──

export type LlmTask =
  | 'summarize'
  | 'fact_check'
  | 'devils_advocate'
  | 'grammar'
  | 'category_suggest'
  | 'rewrite'
  | 'generate_from_summary'
  | 'import_split'
  | 'unify';

export type SummaryVariant = 'plain' | 'mnemonic' | 'acrostic';
export type RewriteMode = 'standard' | 'simplify';

export type ProposalStatus = 'pending' | 'accepted' | 'rejected';

export interface ModelRef {
  provider: string;
  model: string;
}

export interface LlmStatus {
  provider: string;
  live: boolean;
  enabled: boolean;
  auto_accept: boolean;
}

export type LlmExecutionMode = 'disabled' | 'local' | 'cloud' | 'unavailable';

export interface LlmRouteStatus {
  task: LlmTask;
  provider: string;
  model: string;
  execution_mode: LlmExecutionMode;
  available: boolean;
}

export interface CloudLlmProviderDescriptor {
  provider: string;
  display_name: string;
  base_url_required: boolean;
}

export interface CloudLlmProviderSettings {
  provider: string;
  api_key?: string | null;
  base_url?: string | null;
}

export interface CloudLlmModel {
  id: string;
}

export interface CloudLlmConnectionTestResult {
  provider: string;
  display_name: string;
  model_count: number;
  models: CloudLlmModel[];
  authentication_status: 'verified' | 'not_required' | 'not_tested' | 'inconclusive';
}

export interface BuildInfo {
  version: string;
  build_date: string;
}

// Book operational config — mirrors syllepsis_core::config::Config, persisted to _config.yaml.
// Updaters replace a whole sub-config, so always send the complete object read from getBookConfig.
export interface MarkdownConfig {
  dialect_version: string;
}

export interface SummaryConfig {
  max_chars: number;
  max_fraction_of_body: number;
}

export interface CleanupConfig {
  default_vanish_days: number;
  deletion_delay_days: number;
  todo_archive_days: number;
}

export interface PrivacyConfig {
  unlock_delay_hours: number;
  confirmation_delay_hours: number;
  pin_idle_relock_minutes: number;
}

export interface EmbeddingConfig {
  chunk_token_limit: number;
  chunk_overlap_tokens: number;
  dimensions: number;
  model_id: string;
  matryoshka_dims: number | null;
  /** Full-note token budget (head and tail of a longer body); capped by the model's context. */
  max_document_tokens: number;
  passages: PassageConfig;
  images: ImageEmbeddingConfig;
}

/** How Picture and Drawing notes' images are embedded (multimodal embedders only). */
export interface ImageEmbeddingConfig {
  enabled: boolean;
  /** Vision soft tokens per image; must be one of the model's `vision.allowed_soft_token_budgets`. */
  soft_token_budget: number;
  /** Larger images are not decoded (stored as unembeddable). */
  max_decoded_megapixels: number;
}

/** How note bodies are cut into passages for per-paragraph vectors. */
export interface PassageConfig {
  min_passage_words: number;
  max_passage_words: number;
  max_passages_per_note: number;
  passage_batch_size: number;
}

export interface LocalAiDevicePolicy {
  generate_note_embeddings: boolean;
  pause_note_embeddings_on_battery: boolean;
  note_embedding_debounce_seconds: number;
  /** Debounce for a note that has never been embedded (a new capture). */
  first_embedding_debounce_seconds: number;
  model_idle_unload_seconds: number;
}

export interface EmbeddingCoverage {
  total_notes: number;
  fresh_notes: number;
  stale_notes: number;
  missing_notes: number;
  incompatible_notes: number;
  blocked_notes: number;
}

export interface LocalAiFailure {
  occurred_at: string;
  job: string;
  message: string;
}

export interface LocalAiWorkerStatus {
  current_job: string | null;
  pending_llm_jobs: number;
  pending_query_jobs: number;
  pending_note_jobs: number;
  blocked_note_jobs: number;
  note_block_reason: string | null;
  power_source: 'ac' | 'battery' | 'unknown';
  policy: LocalAiDevicePolicy;
  recent_failures: LocalAiFailure[];
}

export interface LocalAiStatus {
  worker: LocalAiWorkerStatus;
  embedding_coverage: EmbeddingCoverage;
  embedding_model_id: string;
  embedding_model_cached: boolean;
}

export interface SearchConfig {
  rrf_k: number;
  category_upweight: number;
  bm25_k1: number;
  bm25_b: number;
  result_limit: number;
  related_limit: number;
  duplicate_similarity: number;
  blind_spot_similarity: number;
  related_minimum_similarity: number;
}

export interface LlmRouting {
  summarize: ModelRef;
  fact_check: ModelRef;
  devils_advocate: ModelRef;
  grammar: ModelRef;
  category_suggest: ModelRef;
  rewrite: ModelRef;
  import_split: ModelRef;
  /** The merge preview's AI unify draft; absent follows `rewrite`. */
  unify?: ModelRef | null;
}

export interface LlmConfig {
  enabled: boolean;
  provider: string;
  local_model: string;
  max_new_tokens: number;
  auto_accept: boolean;
  routing: LlmRouting;
  category_reply_limits: LlmCategoryReplyLimits;
  /** Seconds a local-model job may run before it is stopped. */
  local_job_timeout_seconds: number;
  /** Largest merge, in characters, the AI unify draft accepts; larger ones are refused. */
  unify_max_input_chars: number;
}

/** Category-suggest reply entries longer than these are dropped (prose, refusals). */
export interface LlmCategoryReplyLimits {
  max_words_per_category: number;
  max_chars_per_category: number;
}

export interface SyncConfig {
  enabled: boolean;
  crdt_backend: string;
  conflict_marker: string;
  external_edit_skew_secs: number;
  author: string;
}

export type PageMode = 'single' | 'per_chapter' | 'per_note';

export interface PublishConfig {
  site_title: string | null;
  author: string | null;
  description: string | null;
  base_url: string | null;
  page_mode: PageMode;
}

export interface GitChangedFile {
  path: string;
  status: string;
  stage_by_default: boolean;
}

export interface GitStatusDto {
  available: boolean;
  version?: string;
  is_repository: boolean;
  branch?: string;
  changed_files: GitChangedFile[];
  error?: string;
}

export interface GitCommandReport {
  command: string;
  stdout: string;
  stderr: string;
  hint?: string;
}

export interface SyncActivityEvent {
  happened_at: string;
  source: string;
  kind: string;
  path?: string;
  detail: string;
}

export interface SyncActivitySummary {
  external_updates_24h: number;
  external_updates_7d: number;
  external_note_updates_24h: number;
  latest_external_update_at?: string;
  conflict_copies_7d: number;
  latest_conflict_path?: string;
  latest_conflict_at?: string;
  remote_loro_merges_7d: number;
  latest_remote_loro_merge_note?: string;
  latest_remote_loro_merge_at?: string;
}

export interface OperationalGitSummary {
  available: boolean;
  is_repository: boolean;
  branch?: string;
  changed_file_count: number;
  commit_safe_note_change_count: number;
  error?: string;
}

export interface OperationalCloudSummary {
  provider_count: number;
  connected_provider_count: number;
  connected_provider_names: string[];
  error?: string;
}

export interface OperationalCrdtSummary {
  backend: string;
  sync_enabled: boolean;
  note_count: number;
  sidecar_count: number;
  loro_sidecar_coverage_percent: number;
}

export interface OperationalActivitySummary {
  activity: SyncActivitySummary;
  git: OperationalGitSummary;
  cloud: OperationalCloudSummary;
  crdt: OperationalCrdtSummary;
}

export interface NoteSyncActivity {
  kind: string;
  happened_at: string;
  detail: string;
}

export interface CloudSyncProviderDescriptor {
  provider: string;
  display_name: string;
  auth_url_base: string;
}

export interface CloudSyncProviderStatus {
  provider: string;
  display_name: string;
  connected: boolean;
  requires_loro: boolean;
  active_for_current_book: boolean;
}

export interface CloudSyncConnectStart {
  provider: string;
  auth_url: string;
  redirect_uri: string;
  state: string;
}

export interface CloudBookSummary {
  book_id: string;
  name: string;
  updated_at: string;
  remote_root: string;
  layout: string;
}

/** A cloud `_book.md` / `manifest.json` that could not be read; listed instead of hiding all notebooks. */
export interface UnreadableCloudBookEntry {
  remote_path: string;
  error: string;
}

export interface CloudBookListing {
  books: CloudBookSummary[];
  unreadable_entries: UnreadableCloudBookEntry[];
}

export interface ManagedCloudReport {
  uploaded_patches: string[];
  downloaded_patches: string[];
  uploaded_snapshots: string[];
  reconstructed_notes: string[];
  uploaded_embeddings: string[];
  downloaded_embeddings: string[];
  skipped_notes: number;
  /** Local notes that failed to parse; managed sync leaves them untouched. */
  skipped_unparseable_notes: string[];
  /** Cloud paths of whole-note revisions uploaded (PIN-locked notes, and unlocks). */
  uploaded_whole_note_revisions: string[];
  /** Cloud paths of whole-note revisions written to this device. */
  downloaded_whole_note_revisions: string[];
  /** Book-relative conflict copies kept for locked notes changed on both sides. */
  whole_note_conflict_copies: string[];
  /** Plaintext variants that lost to a locked version, kept in this device's sync trash. */
  plaintext_moved_to_sync_trash: string[];
  /** Whole-note revisions that failed verification (`path: reason`); nothing was written. */
  skipped_unverifiable_whole_note_revisions: string[];
  /** The PIN keycheck was uploaded or downloaded. */
  pinlock_keycheck_transferred: boolean;
  /** This device and the cloud hold different PIN keychecks; neither was touched. */
  pinlock_keycheck_conflict: boolean;
}

export interface SyncReport {
  pushed: string[];
  pulled: string[];
  merged: string[];
  conflicted: string[];
  deleted_local: string[];
  deleted_remote: string[];
  skipped: number;
  /** Paths left for the next pass (an edit landed mid-pass, here or on the remote). */
  deferred: { path: string; reason: 'LocalEditDuringPass' | 'RemoteChangedSinceListing' | 'RemoteReadFailed' }[];
  /** Deferred paths that several passes in a row failed to settle (see sync config
   * `persistently_deferred_after_consecutive_passes`). */
  persistently_deferred: string[];
  /** Cloud-index fragments that could not be read; their files were downloaded instead. */
  unreadable_index_fragments: { path: string; reason: string }[];
  /** Paths left out of the pass on both sides: symlinks sync did not follow (a book link leaving
   * the book, a remote link to/into/around the book, or a link whose target is unavailable). */
  skipped_paths: {
    path: string;
    reason: 'SymlinkLeavesBookRoot' | 'SymlinkTargetUnavailable' | 'RemoteSymlinkOverlapsBook';
  }[];
}

/** A side a sync pass deletes from: this device (`local`) or the remote. */
export type MassDeletionDirection = 'local' | 'remote';

/** Why one side of a sync pass looked suspicious: the other side lists nothing at all, the pass
 * would delete more of the side than the configured limits allow, or the pass answers an earlier
 * refusal but its deletion set changed since (even if now within the limits), so it is asked again. */
export type MassDeletionReason = 'opposite_side_empty' | 'exceeds_deletion_limit' | 'deletion_set_changed_since_answer';

/** One side that tripped the mass-deletion guard, and why. */
export interface RefusedDeletionDirection {
  direction: MassDeletionDirection;
  reason: MassDeletionReason;
}

/** A sync pass refused before applying anything because it would delete most of one side. Lists the
 * pass's whole deletion set on both sides; `refusal_fingerprint` binds an answer to exactly this
 * destination and set. */
export interface MassDeletionRefusal {
  book_id: string;
  /** Provider id (`local_folder`, `google_drive`, ...). */
  provider: string;
  /** The remote folder the pass ran against, as the provider resolved (and normalized) it. */
  resolved_remote_root: string;
  /** The side(s) that tripped the guard, local first. Never empty. */
  refused_directions: RefusedDeletionDirection[];
  /** Book-relative paths the pass would delete on this device, sorted. */
  local_deletion_paths: string[];
  /** Book-relative paths the pass would delete on the remote, sorted. */
  remote_deletion_paths: string[];
  local_deletion_count: number;
  remote_deletion_count: number;
  /** Syncable files on this device when the pass planned. */
  local_syncable_file_count: number;
  /** Syncable files the remote listed when the pass planned. */
  remote_syncable_file_count: number;
  /** Lowercase hex SHA-256 over every field above. */
  refusal_fingerprint: string;
}

/** The user's answer to a mass-deletion refusal, sent when retrying the refused pass against the
 * same target. Both answers apply only if the pass recomputes the same fingerprint (otherwise it is
 * refused again with a new refusal): `propagate_confirmed_deletions` applies every listed deletion;
 * `keep_files` re-creates the missing side of each (local deletions become uploads, remote deletions
 * become downloads). */
export type DeletionOverride =
  | { kind: 'none' }
  | { kind: 'propagate_confirmed_deletions'; refusal_fingerprint: string }
  | { kind: 'keep_files'; refusal_fingerprint: string };

/** Rejection value of `sync_to_folder`. */
export type SyncPassFailure =
  | { kind: 'message'; detail: string }
  | { kind: 'mass_deletion_refused'; detail: MassDeletionRefusal };

/** Result of `forget_sync_state`. */
export interface ForgetSyncStateReport {
  /** Whether a saved sync state existed for the provider. */
  sync_state_deleted: boolean;
  /** Whether the provider's saved cloud folder for this notebook was forgotten with it. */
  saved_remote_root_forgotten: boolean;
}

/** Payload of the `cloud-sync-finished` event: a backgrounded "Sync now" completing, or a
 * background pass refused as a mass deletion. */
export interface CloudSyncFinished {
  provider: string;
  /** The notebook the pass ran for (null when none was open); events for another book are dropped. */
  book_id: string | null;
  report?: SyncReport;
  /** Set on any failure, refusals included (their message). */
  error?: string;
  /** Set when the pass was refused as a mass deletion; nothing was applied. */
  mass_deletion_refusal?: MassDeletionRefusal;
}

/** Payload of the `git-exclusion-refresh-failed` event: an import, create or sync pass saved its
 * changes, but re-deriving the managed `.gitignore` block afterwards failed. */
export interface GitExclusionRefreshFailed {
  book_root: string;
  message: string;
}

/** Payload of the `notes-changed-externally` event: another program changed note files (or, with
 * `book_wide`, categories or config) in the open book. The app's own saves never send it. */
export interface NotesChangedExternally {
  book_root: string;
  note_ids: string[];
  book_wide: boolean;
  /** `_config.yaml` was adopted after an external change, or stopped or resumed parsing:
   * Settings should refetch it. */
  config_changed: boolean;
}

/** Payload of the `note-embedded` event, sent after the embedding worker writes a note's sidecar. */
export interface NoteEmbedded {
  book_root: string;
  note_id: string;
}

export interface DeleteBookCloudCleanupOutcome {
  provider: string;
  attempted: boolean;
  connected: boolean;
  deleted_object_count: number;
  error?: string;
}

export interface DeleteCurrentBookReport {
  book_name: string;
  book_path: string;
  cloud_cleanup: DeleteBookCloudCleanupOutcome[];
}

export interface BookConfig {
  markdown: MarkdownConfig;
  summary: SummaryConfig;
  cleanup: CleanupConfig;
  privacy: PrivacyConfig;
  embedding: EmbeddingConfig;
  search: SearchConfig;
  llm: LlmConfig;
  sync: SyncConfig;
  publish: PublishConfig;
  overlap: OverlapConfig;
  placement: PlacementConfig;
  /** Digest of the `_config.yaml` bytes this config came from. Every `update_*_config` call sends
   * it back; a save against an older file is refused with a `stale_config` error. */
  config_revision: string;
  /** `_book.md`'s `book_id` of the book this config belongs to. Every `update_*_config` call sends
   * it back; a save meant for a book that is no longer open is refused (`other_book_open`). */
  book_id: string;
  /** Why `_config.yaml` on disk does not parse, when it does not: this config is then the last
   * version that did, and every save is refused until the file is fixed or removed. */
  config_file_error: string | null;
}

/** Rejection value of an `update_*_config` command (Rust `ConfigCommandError`). */
export type ConfigCommandError =
  | { kind: 'stale_config'; current: BookConfig }
  | { kind: 'unparseable_config'; message: string; config_file_error: string }
  | { kind: 'other_book_open'; message: string }
  | { kind: 'failed'; message: string };

/** A Table note's cells and the revision (digest) of the CSV bytes they came from
 * (Rust `TableData`). `save_table_data` takes the revision back and refuses a since-changed file. */
export interface TableData {
  rows: string[][];
  csv_revision: string;
}

/** Rejection value of `save_table_data` (Rust `TableDataCommandError`). */
export type TableDataCommandError =
  | { kind: 'stale_table_data'; message: string; current_csv_revision: string }
  | { kind: 'failed'; message: string };

/** Similarity-ranked placement suggestions (no settings panel yet). */
export interface PlacementConfig {
  anchor_suggestion_limit: number;
  minimum_anchor_similarity: number;
  minimum_category_similarity: number;
  /** Most notes one `placement_suggestions` call may ask about. */
  suggestion_batch_note_limit: number;
}

/** Passage-level overlap thresholds (a top-level config section; no settings panel yet). */
export interface OverlapConfig {
  passage_prefilter_dimensions: number;
  passage_prefilter_similarity: number;
  passage_match_similarity: number;
  strong_passage_similarity: number;
  minimum_containment: number;
  mutual_containment: number;
  shingle_words: number;
  shingle_sample_modulus: number;
  shingle_max_document_frequency: number;
  minimum_sampled_shingles: number;
  minimum_shared_shingles: number;
  lsh_bands: number;
  lsh_bits_per_band: number;
  lsh_max_bucket_size: number;
  linear_rescan_note_limit: number;
  shingle_frequency_rescan_note_limit: number;
  max_candidates_per_note: number;
  max_matches_per_candidate: number;
}

export interface Proposal {
  id: string;
  target: string;
  task: LlmTask;
  provider: string;
  model: string;
  live: boolean;
  content: string;
  status: ProposalStatus;
  created_at: string;
  /** The model stopped at its output-token limit, so `content` is incomplete. */
  truncated?: boolean;
  base_body_sha256?: string | null;
}

export interface ModelManifestFile {
  repo_path: string;
  role: string;
  sha256?: string;
  size_bytes?: number;
}

export interface ModelManifest {
  id: string;
  display_name: string;
  repo: string;
  revision: string;
  kind: string;
  quantization: string;
  files: ModelManifestFile[];
  hidden_size: number;
  max_context_tokens: number;
  min_ram_mb: number;
  preferred_execution_providers: string[];
  pooling?: string;
  query_instruction?: string;
  /** Image support of a multimodal embedder; absent or null for text-only models. */
  vision?: VisionManifestSpec | null;
}

export interface VisionManifestSpec {
  allowed_soft_token_budgets: number[];
  vision_output_name: string;
  image_features_input_name: string;
}

export interface ModelDownloadFileReport {
  file_name: string;
  integrity: 'verified' | 'unverified' | { mismatch: { expected: string; actual: string } };
}

export interface ModelDownloadReport {
  model_id: string;
  downloaded_files: ModelDownloadFileReport[];
}

export type ModelFileCacheState =
  | 'missing'
  | 'wrong_size'
  | 'present'
  | 'verified'
  | 'unverified'
  | 'mismatch';

export interface ModelFileCacheStatus {
  file_name: string;
  repo_path: string;
  role: string;
  expected_size_bytes?: number;
  actual_size_bytes?: number;
  sha256_configured: boolean;
  state: ModelFileCacheState;
  mismatch_expected?: string;
  mismatch_actual?: string;
}

export interface ModelCacheStatus {
  model_id: string;
  display_name: string;
  kind: string;
  cached: boolean;
  loadable: boolean;
  files: ModelFileCacheStatus[];
}

// ── Privacy & lifecycle (mirrors syllepsis_core::app::lifecycle) ──

export interface NoteRef {
  id: string;
  title: string;
}

export interface LockedNote {
  id: string;
  title: string;
  mode: LockMode;
  /** When a pending lock removal takes effect; null when none is pending (or it never can). */
  unlock_effective_at: string | null;
}

/** Outcome of a trash purge: lock-mode notes trashed within the confirmation delay are skipped. */
export interface TrashPurgeOutcome {
  purged: string[];
  skipped_awaiting_confirmation_delay: string[];
  /** Notes whose pending lock removal became due and was applied by the sweep. */
  unlocked: string[];
  /** Note files that could not be read during the purge (any of them may still be in trash). */
  unreadable_note_file_count?: number;
}

/** `restore_note`: the restored note plus a notice (e.g. a restored merged source is not re-placed). */
export type RestoredNote = NoteDto & { restore_notice: string | null };

export interface PendingDeletion {
  id: string;
  title: string;
  marked_at: string;
  purge_at: string;
}

export interface PolicyOverview {
  hidden_notes: NoteRef[];
  search_excluded_notes: NoteRef[];
  publish_excluded_notes: NoteRef[];
  archived_notes: NoteRef[];
  locked_notes: LockedNote[];
  pin_locked_notes: NoteRef[];
  pending_deletion: PendingDeletion[];
  /** Categories hidden themselves (their notes stay visible). */
  hidden_categories: string[];
  /** Categories whose tagged notes are hidden. */
  notes_hidden_categories: string[];
  search_excluded_categories: string[];
  publish_excluded_categories: string[];
  unlock_delay_hours: number;
  confirmation_delay_hours: number;
}

// ── PIN-locked notes (mirrors syllepsis_tauri::commands::pinlock) ──

export interface PinLockStatus {
  configured: boolean;
  hint: string | null;
  unlocked: boolean;
  idle_relock_minutes: number;
  remembered_key_available: boolean;
}

// ── Knowledge packs (mirrors syllepsis_core::app::pack and ::pack) ──

export type ExportKind = 'pack' | 'book';

export interface PackManifest {
  id: string;
  name: string;
  version: string;
  description: string;
  export_kind: ExportKind;
}

export type LockedNoteHandling = 'skip' | 'decrypt';

export interface ExportSpec {
  id: string;
  name: string;
  version: string;
  description: string;
  categories: string[];
  note_ids: string[];
  export_all: boolean;
  include_commentary?: boolean;
  locked_note_handling?: LockedNoteHandling;
}

export interface ExportPackResult {
  manifest: PackManifest;
  skippedLockedNotes: number;
}

export type ImportStatus = 'new' | 'update' | 'locally_modified';

export interface ImportNotePreview {
  id: string;
  title: string;
  status: ImportStatus;
  /** Resolutions the import will honor (empty unless locally_modified). */
  available_resolutions: NoteResolution[];
}

export interface CategoryMapping {
  incoming: string;
  suggested_local: string | null;
}

export interface ImportPreview {
  manifest: PackManifest;
  notes: ImportNotePreview[];
  category_suggestions: CategoryMapping[];
}

export type NoteResolution = 'overwrite' | 'merge' | 'commentary' | 'duplicate' | 'skip';

export interface ImportOptions {
  selected_note_ids: string[];
  category_map: Record<string, string>;
  resolutions?: Record<string, NoteResolution>;
}

export interface ImportReport {
  imported: string[];
  skipped_locally_modified: string[];
  skipped_pin_locked: string[];
  skipped_merge_unavailable: string[];
  created_categories: string[];
  overwritten: string[];
  merged: string[];
  commentary_created: string[];
  duplicated: string[];
}

// ── Text import (mirrors syllepsis_core::app::text_import) ──

export type TextImportSplitMode = 'one_note' | 'non_empty_line' | 'paragraph' | 'smart' | 'outline';
export type TextImportBlockKind = 'paragraph' | 'list' | 'table' | 'code';
export type TextImportPriorPreviewTarget = 'none' | 'previous_imported_note' | 'category' | 'existing_note';

export interface TextImportOptions {
  split_mode: TextImportSplitMode;
  detect_headings: boolean;
  detect_lists: boolean;
  detect_tables: boolean;
  detect_code_blocks: boolean;
  convert_indented_lists: boolean;
  outline_promote_min_lines: number;
  outline_promote_min_chars: number;
  outline_promote_max_depth: number;
  outline_category_min_children: number;
  outline_group_loose_lines: boolean;
}

export interface TextImportPriorPreview {
  target: TextImportPriorPreviewTarget;
  target_label?: string | null;
  kind: PriorKind;
}

export interface TextImportPreviewItem {
  index: number;
  title: string;
  body: string;
  block_kind: TextImportBlockKind;
  category_context?: string | null;
  intended_prior?: TextImportPriorPreview | null;
  warnings: string[];
  categories: string[];
  parent_index?: number | null;
  depth: number;
}

export interface TextImportCategoryPreview {
  name: string;
  long_name: string;
  heading_level: number;
}

export interface TextImportFrontmatter {
  created?: string | null;
  updated?: string | null;
  tags: string[];
  aliases: string[];
  status?: NoteStatus | null;
}

export interface TextImportPreview {
  items: TextImportPreviewItem[];
  categories: TextImportCategoryPreview[];
  warnings: string[];
  frontmatter?: TextImportFrontmatter | null;
}

export type TextImportPlacement =
  | { kind: 'unsorted' }
  | { kind: 'category'; category: string }
  | { kind: 'after_note'; note_id: string };

export interface TextImportCommitRequest {
  items: TextImportPreviewItem[];
  categories: TextImportCategoryPreview[];
  placement: TextImportPlacement;
  frontmatter?: TextImportFrontmatter | null;
}

/** An I/O error stopped the write: this item and every later one were not saved. */
export interface TextImportCommitFailure {
  item_position: number;
  message: string;
}

export interface TextImportReport {
  imported: string[];
  /** Positions in `request.items` of the saved items, in the same order as `imported`. */
  imported_item_positions: number[];
  created_categories: string[];
  first_note_id?: string | null;
  failure: TextImportCommitFailure | null;
}

/** One preview item for the "possibly already in the book" check, keyed by its preview item key. */
export interface ImportDuplicateCheckItem {
  item_key: string;
  title: string;
  body: string;
}

/** An existing (searchable) note a preview item may repeat. A signal is null when not computed
 * or below its threshold. */
export interface ImportDuplicateMatch {
  note_id: string;
  title: string;
  /** Share of the item's text found in the note (0..1). */
  lexical_containment?: number | null;
  /** Cosine of the item's meaning with the note's closest passage. */
  semantic_similarity?: number | null;
}

/** Whether an item was also checked by meaning, and if not, why. */
export type ImportSemanticCoverage = 'checked' | 'too_short' | 'past_limit' | 'unavailable';

export interface ImportDuplicateItemResult {
  item_key: string;
  matches: ImportDuplicateMatch[];
  semantic_coverage: ImportSemanticCoverage;
}

export interface ImportDuplicateCheckReport {
  items: ImportDuplicateItemResult[];
  /** Why the meaning check did not run or stopped (no embedding model, worker stopped, superseded). */
  semantic_unavailable_reason?: string | null;
  /** Notes not yet embedded, compared with meaning-checked items by wording only. */
  notes_compared_by_wording_only: number;
}

// Deterministic keyword suggestion over preview items (text_import::keywords).
export interface TextImportCategorySuggestion {
  name: string;
  label: string;
  score: number;
  item_indices: number[];
}

// LLM chunking of preview items (text_import::chunks).
export interface TextImportLlmChunk {
  index: number;
  heading?: string | null;
  text: string;
  item_indices: number[];
  warnings: string[];
}

// One note proposed by an import_split LLM run (llm::service::ProposedImportNote).
export interface ProposedImportNote {
  title: string;
  body: string;
  categories: string[];
}

// Import-split job queue (commands::text_import_llm).
export interface ImportLlmChunkRequest {
  chunk_index: number;
  heading?: string | null;
  text: string;
  model_override?: ModelRef | null;
  prompt_override?: string | null;
}

export interface ImportLlmJobResult {
  job_id: string;
  chunk_index: number;
  status: QueuedLlmJobStatus;
  proposed: ProposedImportNote[];
  raw_output?: string | null;
  error?: string | null;
}

// ── Plugins (mirrors syllepsis_core::app::plugin::PluginDescriptor) ──

export type PluginKind = 'import_source' | 'code_block_renderer';
export type PluginSource = 'builtin' | 'user';

export interface PluginDescriptor {
  id: string;
  name: string;
  version: string;
  description: string;
  kind: PluginKind;
  languages: string[];
  import_extensions: string[];
  source: PluginSource;
  enabled: boolean;
}

// ── Note load issues (mirrors syllepsis_core::storage::NoteLoadIssue) ──

export interface NoteLoadIssue {
  path: string;
  ulid: string | null;
  error: string;
}

// ── Book statistics (mirrors syllepsis_core::app::commands::BookStats) ──

export interface BookStats {
  total_notes: number;
  sorted_notes: number;
  unsorted_notes: number;
  hidden_notes: number;
  archived_notes: number;
  starred_notes: number;
  notes_by_type: Record<string, number>;
  notes_by_category: Record<string, number>;
  total_categories: number;
  notes_with_location: number;
  avg_word_count: number;
  notes_with_attachments: number;
  ai_generated_notes: number;
  uncategorized_notes: number;
  created_this_week: number;
  updated_this_week: number;
  overdue_tasks: number;
  core_priority_notes: number;
  scheduled_for_deletion: number;
}

// ── Style cards (mirrors syllepsis_core::model::style_card) ──

export type StyleVerbosity = 'succinct' | 'standard' | 'expansive';
export type StylePerspective =
  | 'first_person_singular'
  | 'first_person_plural'
  | 'first_person_soliloquy'
  | 'second_person'
  | 'third_person_objective'
  | 'third_person_omniscient'
  | 'third_person_limited';
export type StyleReadingLevel = 'elementary' | 'accessible' | 'advanced' | 'expert';
export type StyleVoice = 'active' | 'passive';

export interface StylePattern {
  text: string;
}

export interface StyleExemplar {
  text: string;
}

export interface StyleCard {
  id: string;
  version: number;
  name: string;
  short_description: string;
  verbosity: StyleVerbosity;
  perspective: StylePerspective;
  reading_level: StyleReadingLevel;
  voice: StyleVoice;
  patterns: StylePattern[];
  exemplars: StyleExemplar[];
  source_urls: string[];
}

// ── Category embedding stats ──

export interface CategoryEmbeddingStats {
  total_notes: number;
  embedded_notes: number;
  has_vector: boolean;
}

// ── Publishing & serving (mirrors syllepsis_core::app::publish) ──

export interface PublishReport {
  index_path: string;
  published_notes: number;
  excluded_private: number;
  pages_written: string[];
  withheld_notes: NoteRef[];
  stale_removed: string[];
  /** `assets/...` paths a published note references that are missing or unreadable, so they were not copied. */
  missing_assets: string[];
}

export interface GitignoreReport {
  excluded_paths: string[];
  /** Excluded paths just removed from the git index (`git rm --cached`); files stay on disk. */
  untracked_paths: string[];
}

// ── Local search API ──

export interface SearchApiStatus {
  enabled: boolean;
  port: number;
  token: string | null;
  rest_url: string;
  mcp_url: string;
}
