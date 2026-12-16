// Why a note sits with the others in its group, in words: links between them, shared categories, the
// group member closest in meaning, and book-order neighbours inside the group. A cluster on its own only says
// "these are near each other"; the reasons let a writer judge whether the grouping is real before
// naming it. Built from the analysis result only, so it costs no backend call.

import type { GraphAnalysisNode, GraphAnalysisResult, GraphMode } from '../../types';
import { graphNodeTitle } from './graphSelection';

/** Categories named per note; more than two reads as a tag dump rather than a reason. */
export const SHARED_CATEGORY_REASON_LIMIT = 2;
/** A category counts as shared when at least this many group members carry it. */
const SHARED_CATEGORY_MINIMUM_MEMBERS = 2;

/** When nothing more specific explains a note's place, say what put it there. */
const LAYOUT_REASON_BY_MODE: Record<GraphMode, string> = {
  categories: 'Grouped with these notes by category',
  pillars: 'Placed near these notes by meaning',
  communities: 'Connected to these notes by similarity',
  density: 'In the same dense region',
  timeline: 'Grouped with these notes by category',
};

export interface GraphMemberRelations {
  /** One short phrase per reason, strongest first. Never empty. */
  reasons: string[];
}

/** Category names a reason may show: a category marked hidden keeps its name out of lists (the
 * graph payload carries every category, hidden ones included), so it never explains a grouping. */
function categoryCountsAmong(
  members: readonly GraphAnalysisNode[], hiddenCategoryNames: ReadonlySet<string>,
): Map<string, number> {
  const counts = new Map<string, number>();
  for (const member of members) {
    for (const category of new Set(member.categories)) {
      if (hiddenCategoryNames.has(category)) continue;
      counts.set(category, (counts.get(category) ?? 0) + 1);
    }
  }
  return counts;
}

function sharedCategoryReason(
  node: GraphAnalysisNode, categoryCounts: ReadonlyMap<string, number>,
): string | null {
  const shared = [...new Set(node.categories)]
    .map((category) => ({ category, count: categoryCounts.get(category) ?? 0 }))
    .filter(({ count }) => count >= SHARED_CATEGORY_MINIMUM_MEMBERS)
    .sort((left, right) => right.count - left.count || left.category.localeCompare(right.category))
    .slice(0, SHARED_CATEGORY_REASON_LIMIT);
  if (shared.length === 0) return null;
  const otherCount = Math.max(...shared.map(({ count }) => count)) - 1;
  const othersText = otherCount === 1 ? '1 other' : `${otherCount} others`;
  return `Shares ${shared.map(({ category }) => `#${category}`).join(', ')} with ${othersText}`;
}

/** Linked notes named per note; the rest are counted. */
const NAMED_LINK_LIMIT = 1;

/** Everything about one group that each member's reasons read, built once per group so a large
 * cluster costs one pass over the edges rather than one per member. */
interface GroupRelationIndex {
  membersById: Map<string, GraphAnalysisNode>;
  categoryCounts: Map<string, number>;
  /** The other members each one links to or is linked from. */
  linkedIdsById: Map<string, string[]>;
  /** Strongest similarity to another member, per member. */
  closestNeighbourById: Map<string, { neighbourId: string; similarity: number }>;
  /** Book order inside the group: who each member follows, and who follows it. */
  priorById: Map<string, string>;
  followerById: Map<string, string>;
}

/** Uses every semantic edge the analysis returned, not only the ones drawn: the similarity
 * slider is a display filter and should not change the explanation. */
function indexGroupRelations(
  group: readonly GraphAnalysisNode[], result: GraphAnalysisResult, hiddenCategoryNames: ReadonlySet<string>,
): GroupRelationIndex {
  const membersById = new Map(group.map((member) => [member.id, member]));
  const closestNeighbourById = new Map<string, { neighbourId: string; similarity: number }>();
  const offerNeighbour = (memberId: string, neighbourId: string, similarity: number) => {
    const current = closestNeighbourById.get(memberId);
    if (!current || similarity > current.similarity) closestNeighbourById.set(memberId, { neighbourId, similarity });
  };
  for (const edge of result.semantic_edges) {
    if (edge.source === edge.target || !membersById.has(edge.source) || !membersById.has(edge.target)) continue;
    offerNeighbour(edge.source, edge.target, edge.similarity);
    offerNeighbour(edge.target, edge.source, edge.similarity);
  }
  const linkedIdsById = new Map<string, string[]>();
  const offerLink = (memberId: string, linkedId: string) => {
    linkedIdsById.set(memberId, [...(linkedIdsById.get(memberId) ?? []), linkedId]);
  };
  for (const edge of result.link_edges) {
    if (!membersById.has(edge.source) || !membersById.has(edge.target)) continue;
    offerLink(edge.source, edge.target);
    offerLink(edge.target, edge.source);
  }
  const priorById = new Map<string, string>();
  const followerById = new Map<string, string>();
  // A prior edge points from the follower (source) to the note it comes after (target).
  for (const edge of result.prior_edges) {
    if (edge.source === edge.target || !membersById.has(edge.source) || !membersById.has(edge.target)) continue;
    if (!priorById.has(edge.source)) priorById.set(edge.source, edge.target);
    if (!followerById.has(edge.target)) followerById.set(edge.target, edge.source);
  }
  return { membersById, categoryCounts: categoryCountsAmong(group, hiddenCategoryNames), linkedIdsById, closestNeighbourById, priorById, followerById };
}

function memberTitle(index: GroupRelationIndex, nodeId: string): string {
  return graphNodeTitle(index.membersById.get(nodeId)!);
}

function linkedReason(node: GraphAnalysisNode, index: GroupRelationIndex): string | null {
  const linkedIds = index.linkedIdsById.get(node.id);
  if (!linkedIds) return null;
  const named = linkedIds.slice(0, NAMED_LINK_LIMIT).map((id) => `“${memberTitle(index, id)}”`).join(', ');
  const unnamedCount = linkedIds.length - NAMED_LINK_LIMIT;
  return unnamedCount > 0 ? `Linked with ${named} and ${unnamedCount} more` : `Linked with ${named}`;
}

function closestInMeaningReason(node: GraphAnalysisNode, index: GroupRelationIndex): string | null {
  const closest = index.closestNeighbourById.get(node.id);
  return closest ? `Closest in meaning: “${memberTitle(index, closest.neighbourId)}”` : null;
}

function bookOrderReason(node: GraphAnalysisNode, index: GroupRelationIndex): string | null {
  const priorId = index.priorById.get(node.id);
  if (priorId) return `Follows “${memberTitle(index, priorId)}” in the book`;
  const followerId = index.followerById.get(node.id);
  return followerId ? `Followed by “${memberTitle(index, followerId)}” in the book` : null;
}

function relationsFromIndex(node: GraphAnalysisNode, index: GroupRelationIndex, mode: GraphMode): GraphMemberRelations {
  const reasons = [
    linkedReason(node, index),
    sharedCategoryReason(node, index.categoryCounts),
    closestInMeaningReason(node, index),
    bookOrderReason(node, index),
  ].filter((reason): reason is string => reason !== null);
  return { reasons: reasons.length > 0 ? reasons : [LAYOUT_REASON_BY_MODE[mode]] };
}

/** Why `node` relates to `group`: its cluster's members, or every note for a note outside any
 * cluster. */
export function describeGraphMemberRelations(
  node: GraphAnalysisNode, group: readonly GraphAnalysisNode[], result: GraphAnalysisResult,
  hiddenCategoryNames: ReadonlySet<string>,
): GraphMemberRelations {
  return relationsFromIndex(node, indexGroupRelations(group, result, hiddenCategoryNames), result.mode);
}

/** Relations for every member of one group, from one index of the group. */
export function describeGroupRelations(
  group: readonly GraphAnalysisNode[], result: GraphAnalysisResult, hiddenCategoryNames: ReadonlySet<string>,
): Map<string, GraphMemberRelations> {
  const index = indexGroupRelations(group, result, hiddenCategoryNames);
  return new Map(group.map((member) => [member.id, relationsFromIndex(member, index, result.mode)]));
}
