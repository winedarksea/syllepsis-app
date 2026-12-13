// Registered scenarios, in run order. Each module default-exports { name, description, run }.
import bookShell from './bookShell.mjs';
import importReviewProgress from './importReviewProgress.mjs';
import linksWhileWriting from './linksWhileWriting.mjs';
import noteboxPlacement from './noteboxPlacement.mjs';
import resumableImport from './resumableImport.mjs';
import soundJournal from './soundJournal.mjs';
import splitExtract from './splitExtract.mjs';
import viewTour from './viewTour.mjs';

export const SCENARIOS = [viewTour, noteboxPlacement, soundJournal, linksWhileWriting, bookShell, splitExtract, resumableImport, importReviewProgress];
