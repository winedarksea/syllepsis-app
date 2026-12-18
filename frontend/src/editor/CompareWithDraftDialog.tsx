// "Compare with draft": a found passage beside the draft text it may repeat, with the differing
// words marked on both sides (core compare_text_wording), and two changes to the draft, each
// previewed first: insert the passage at the caret with a link back to where it came from, or put
// it in place of the selected text. The dialog changes nothing itself; the host applies the
// chosen change once the lookup has closed (applyDraftChange), as the link insert does.

import { useEffect, useState } from 'react';
import { DescribedErrorMessage } from '../components/DescribedErrorMessage';
import { Dialog } from '../components/Dialog';
import { api } from '../lib/api';
import { describeError, type DescribedError } from '../lib/describeError';
import { foundPassageText, type FoundPassageText } from '../lib/foundPassageText';
import type { NoteDto, SearchHit, SearchHitPassage, TextWordingComparison } from '../types';
import { PassageHighlight } from '../views/duplicates/PassageHighlight';
import { mostTellingDifference, wordingRelationIsWorthStating } from '../views/duplicates/wordingRelation';
import { WordingRelationText } from '../views/duplicates/WordingRelationText';
import type { DraftChangeRequest } from './applyDraftChange';
import { draftChangePreview } from './draftChangePreview';
import { comparedDraftText, type DraftSnapshot } from './draftPassageTarget';
import { passageWithSourceLink } from './passageWithSourceLink';
import '../views/duplicates/DuplicateReview.css';
import './CompareWithDraft.css';

export const PASSAGE_CHANGED_NOTICE = 'This passage changed after the search, so only the words the search found are shown.';
/** Why Replace is off for such a passage: the quote or excerpt is a fragment, not the passage. */
export const REPLACE_NEEDS_WHOLE_PASSAGE = 'The passage changed after the search, so only its found words can be inserted.';
export const PIN_LOCKED_PASSAGE_NOTICE = 'This note is PIN-locked. Unlock it to compare its text.';

type CompareLoad =
  | { status: 'loading' }
  | { status: 'locked' }
  | { status: 'failed'; error: DescribedError }
  | { status: 'loaded'; note: NoteDto; found: FoundPassageText; wording: TextWordingComparison | null };

function useCompareLoad(hit: SearchHit, passage: SearchHitPassage, draftText: string): CompareLoad {
  const [load, setLoad] = useState<CompareLoad>({ status: 'loading' });
  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const note = await api.getNote(hit.note_id);
        if (note.pin_locked) {
          if (!cancelled) setLoad({ status: 'locked' });
          return;
        }
        const found = foundPassageText(note.body, passage);
        // The texts still show without marks when the comparison fails.
        const wording = await api.compareTextWording(found.text, draftText).catch(() => null);
        if (!cancelled) setLoad({ status: 'loaded', note, found, wording });
      } catch (error) {
        if (!cancelled) setLoad({ status: 'failed', error: describeError(error) });
      }
    })();
    return () => { cancelled = true; };
  }, [hit.note_id, passage, draftText]);
  return load;
}

function ChangePreview({ snapshot, request, passageChanged }: {
  snapshot: DraftSnapshot;
  request: DraftChangeRequest;
  /** What goes in is the search's quote or excerpt, not the whole passage. */
  passageChanged: boolean;
}) {
  const preview = draftChangePreview(snapshot, request);
  return (
    <section className="dr-side" aria-label="Your draft after the change">
      {passageChanged && <p className="compare-draft-notice" role="status">{PASSAGE_CHANGED_NOTICE}</p>}
      <p className="compare-draft-notice">
        {request.kind === 'insert'
          ? 'Inserted at the caret, as its own paragraphs, with a link back to the source.'
          : 'Takes the place of the text you selected.'}
        {!preview.hasContext && ' The rest of the section is not shown.'}
      </p>
      <pre className="dr-body">
        {preview.before}
        {preview.removed && <del className="compare-draft-removed">{preview.removed}</del>}
        <ins className="compare-draft-added">{preview.added}</ins>
        {preview.after}
      </pre>
    </section>
  );
}

export function CompareWithDraftDialog({ hit, passage, snapshot, onApply, onClose }: {
  hit: SearchHit;
  passage: SearchHitPassage;
  snapshot: DraftSnapshot;
  /** Called with the previewed change; the host closes the dialog and applies it. */
  onApply: (request: DraftChangeRequest) => void;
  onClose: () => void;
}) {
  const draftText = comparedDraftText(snapshot);
  const load = useCompareLoad(hit, passage, draftText);
  const [preview, setPreview] = useState<DraftChangeRequest | null>(null);
  const loaded = load.status === 'loaded' ? load : null;
  const differences = loaded?.wording?.comparison.differences ?? [];
  const wording = loaded?.wording?.comparison ?? null;
  const comparedWordLimit = loaded?.wording?.compared_first_words_only ?? null;

  const changeOf = (kind: DraftChangeRequest['kind']): DraftChangeRequest | null => (loaded
    ? { kind, markdown: kind === 'insert' ? passageWithSourceLink(loaded.found.text, hit, passage, loaded.note) : loaded.found.text }
    : null);
  const previewChange = (kind: DraftChangeRequest['kind']) => setPreview(changeOf(kind));

  return (
    <Dialog
      open
      onClose={onClose}
      title={preview ? (preview.kind === 'insert' ? 'Preview: insert passage' : 'Preview: replace selection') : 'Compare with draft'}
      size="lg"
      sheet
      className="compare-notes-dialog compare-draft-dialog"
      actions={preview ? <>
        <button type="button" className="btn btn--ghost" onClick={() => setPreview(null)}>Back</button>
        <button type="button" className="btn btn--primary" onClick={() => onApply(preview)}>
          {preview.kind === 'insert' ? 'Insert' : 'Replace'}
        </button>
      </> : <>
        <button type="button" className="btn btn--ghost" onClick={onClose}>Close</button>
        {snapshot.selectedText && (
          <button
            type="button" className="btn" disabled={!loaded || !loaded.found.isWholePassage}
            title={loaded && !loaded.found.isWholePassage ? REPLACE_NEEDS_WHOLE_PASSAGE : undefined}
            onClick={() => previewChange('replace')}
          >
            Replace selection with passage…
          </button>
        )}
        <button type="button" className="btn btn--primary" disabled={!loaded} onClick={() => previewChange('insert')}>
          Insert passage at cursor…
        </button>
      </>}
    >
      {load.status === 'loading' && <p className="dr-state" role="status">Loading…</p>}
      {load.status === 'locked' && <p className="dr-body dr-body-empty">{PIN_LOCKED_PASSAGE_NOTICE}</p>}
      {load.status === 'failed' && <DescribedErrorMessage error={load.error} prefix="Could not load the passage: " />}
      {loaded && preview && <ChangePreview snapshot={snapshot} request={preview} passageChanged={!loaded.found.isWholePassage} />}
      {loaded && !preview && <>
        {wording && wordingRelationIsWorthStating(wording) && (
          <p className="dr-relation">
            <strong className="dr-relation__wording">
              <WordingRelationText relation={wording.relation} difference={mostTellingDifference(wording)} />
            </strong>
          </p>
        )}
        {!loaded.found.isWholePassage && <p className="compare-draft-notice" role="status">{PASSAGE_CHANGED_NOTICE}</p>}
        {loaded.wording === null && <p className="compare-draft-notice">The differing words could not be marked.</p>}
        {comparedWordLimit !== null && (
          <p className="compare-draft-notice">
            Too long to compare in full: only the first {comparedWordLimit} words were compared, so later differences are not marked.
          </p>
        )}
        <div className="dr-sides">
          <section className="dr-side" aria-label="Found passage">
            <header className="dr-side-header">
              <strong>Found passage</strong>
              <span className="dr-chapter">{[hit.title || hit.first_line, passage.heading].filter(Boolean).join(' › ')}</span>
            </header>
            <PassageHighlight body={loaded.found.text} passages={[]} differences={differences.map((difference) => ({ range: difference.own_range }))} />
          </section>
          <section className="dr-side" aria-label="Your draft">
            <header className="dr-side-header">
              <strong>Your draft</strong>
              <span className="dr-chapter">{snapshot.selectedText ? 'The text you selected' : 'The section you were writing in'}</span>
            </header>
            <PassageHighlight body={draftText} passages={[]} differences={differences.map((difference) => ({ range: difference.other_range }))} />
          </section>
        </div>
      </>}
    </Dialog>
  );
}
