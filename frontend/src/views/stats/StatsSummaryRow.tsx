// One label/value line of a stats summary panel, shared by the Stats tabs.

export function SummaryRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="stats-summary-row">
      <span>{label}</span>
      <strong>{value}</strong>
    </div>
  );
}
