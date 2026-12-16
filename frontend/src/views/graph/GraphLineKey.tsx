// What the map's two kinds of line mean: a link someone wrote, or a likeness the model found. Shown
// with the selected cluster, where the lines are read; the Key sheet repeats it with the rest.

export function GraphLineKey() {
  return (
    <p className="gv-line-key">
      <span><i className="gv-legend-line link" />Linked</span>
      <span><i className="gv-legend-line semantic" />Similar in meaning</span>
    </p>
  );
}
