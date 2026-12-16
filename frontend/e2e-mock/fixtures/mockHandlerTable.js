// Assembles the command → handler table from the per-domain handler modules and dispatches
// invokes against it. A handler is either a fixed value or a function of the invoke args.
import { checklistHandlers } from './handlers/checklistHandlers.js';
import { followUpHandlers } from './handlers/followUpHandlers.js';
import { graphHandlers } from './handlers/graphHandlers.js';
import { importHandlers } from './handlers/importHandlers.js';
import { insightHandlers } from './handlers/insightHandlers.js';
import { libraryHandlers } from './handlers/libraryHandlers.js';
import { linkAndJobHandlers } from './handlers/linkAndJobHandlers.js';
import { noteComparisonHandlers } from './handlers/noteComparisonHandlers.js';
import { noteHandlers } from './handlers/noteHandlers.js';
import { noteStructureHandlers } from './handlers/noteStructureHandlers.js';
import { openQuestionHandlers } from './handlers/openQuestionHandlers.js';
import { packHandlers } from './handlers/packHandlers.js';
import { placementHandlers } from './handlers/placementHandlers.js';
import { searchApiHandlers } from './handlers/searchApiHandlers.js';
import { searchHandlers } from './handlers/searchHandlers.js';
import { tableHandlers } from './handlers/tableHandlers.js';
import { taskHandlers } from './handlers/taskHandlers.js';
import { worldHandlers } from './handlers/worldHandlers.js';

const HANDLER_GROUPS = [
  libraryHandlers, noteHandlers, noteComparisonHandlers, noteStructureHandlers, searchHandlers, searchApiHandlers, placementHandlers, graphHandlers,
  insightHandlers, taskHandlers, checklistHandlers, followUpHandlers, openQuestionHandlers, tableHandlers, linkAndJobHandlers, importHandlers,
  worldHandlers, packHandlers,
];

export function createMockHandlerTable(state) {
  const table = {};
  for (const buildGroup of HANDLER_GROUPS) {
    for (const [command, handler] of Object.entries(buildGroup(state))) {
      // Two groups answering one command would make the winner depend on import order.
      if (command in table) throw new Error(`mock command defined twice: ${command}`);
      table[command] = handler;
    }
  }
  return table;
}

const jsonRoundTrip = (value) => JSON.parse(JSON.stringify(value));

/**
 * Runs one command. JSON round trips in both directions mirror Tauri's serialization: the mock
 * state never aliases the frontend's objects (an in-place edit of an unsaved draft must not look
 * persisted), callers get a copy of every reply, and undefined fields disappear.
 */
export async function dispatchMockCommand(table, command, args) {
  if (!Object.hasOwn(table, command)) throw new Error(`not mocked: ${command}`);
  const handler = table[command];
  const result = typeof handler === 'function' ? await handler(args == null ? {} : jsonRoundTrip(args)) : handler;
  return result === undefined ? null : jsonRoundTrip(result);
}
