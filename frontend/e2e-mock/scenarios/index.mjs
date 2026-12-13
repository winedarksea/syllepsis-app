// Registered scenarios, in run order. Each module default-exports { name, description, run }.
import bookShell from './bookShell.mjs';
import noteboxPlacement from './noteboxPlacement.mjs';
import soundJournal from './soundJournal.mjs';
import viewTour from './viewTour.mjs';

export const SCENARIOS = [viewTour, noteboxPlacement, soundJournal, bookShell];
