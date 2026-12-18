// Registered scenarios, in run order. Each module default-exports { name, description, run }, and
// optionally `profiles` (the only profiles it runs on) and `androidWebView` (emulate the Android app).
import androidBack from './androidBack.mjs';
import bookArrange from './bookArrange.mjs';
import bookReading from './bookReading.mjs';
import bookShell from './bookShell.mjs';
import categoryCapture from './categoryCapture.mjs';
import collectedNotes from './collectedNotes.mjs';
import compactEditorTyping from './compactEditorTyping.mjs';
import editorControls from './editorControls.mjs';
import editorRail from './editorRail.mjs';
import finishWithFollowUp from './finishWithFollowUp.mjs';
import graphCanvasPan from './graphCanvasPan.mjs';
import graphClusters from './graphClusters.mjs';
import graphPhoneLayout from './graphPhoneLayout.mjs';
import importDecisions from './importDecisions.mjs';
import importReviewProgress from './importReviewProgress.mjs';
import knowledgePacks from './knowledgePacks.mjs';
import linksWhileWriting from './linksWhileWriting.mjs';
import newLinkedNote from './newLinkedNote.mjs';
import noteImportForm from './noteImportForm.mjs';
import noteboxPlacement from './noteboxPlacement.mjs';
import listRowSurfaces from './listRowSurfaces.mjs';
import noteboxRows from './noteboxRows.mjs';
import passageLinks from './passageLinks.mjs';
import compareWithDraft from './compareWithDraft.mjs';
import placementDecisionFirst from './placementDecisionFirst.mjs';
import resumableImport from './resumableImport.mjs';
import searchApiSettings from './searchApiSettings.mjs';
import searchInCategory from './searchInCategory.mjs';
import searchStableResults from './searchStableResults.mjs';
import soundJournal from './soundJournal.mjs';
import sourceImport from './sourceImport.mjs';
import splitExtract from './splitExtract.mjs';
import statsAndFilters from './statsAndFilters.mjs';
import tableKeyboard from './tableKeyboard.mjs';
import taskBoardPhone from './taskBoardPhone.mjs';
import taskHandoff from './taskHandoff.mjs';
import viewTour from './viewTour.mjs';
import viewportDialogsMenus from './viewportDialogsMenus.mjs';
import worldsMap from './worldsMap.mjs';
import duplicateReviewPairFirst from './duplicateReviewPairFirst.mjs';

export const SCENARIOS = [
  viewTour, editorControls, noteboxPlacement, soundJournal, linksWhileWriting, bookShell, splitExtract, finishWithFollowUp, bookArrange, graphClusters, tableKeyboard, editorRail, searchApiSettings, resumableImport, importReviewProgress, importDecisions, sourceImport, noteImportForm, knowledgePacks, statsAndFilters, androidBack,
  viewportDialogsMenus, searchStableResults, graphCanvasPan,
  placementDecisionFirst,
  taskBoardPhone,
  taskHandoff,
  duplicateReviewPairFirst,
  compactEditorTyping,
  worldsMap,
  graphPhoneLayout,
  passageLinks,
  compareWithDraft,
  bookReading,
  noteboxRows,
  listRowSurfaces,
  categoryCapture,
  collectedNotes,
  newLinkedNote,
  searchInCategory,
];
