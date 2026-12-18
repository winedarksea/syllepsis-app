// The tag on a completion log row whose note is archived: shown only when the log was asked to
// include archived tasks, so the user can tell them from the tasks still in the book's views.

export function ArchivedTaskTag() {
  return <span className="bv-completion-log__archived-tag" title="This note is archived">Archived</span>;
}
