import type { BlockData } from "../../../bindings";

export default function StageTable({ data, label }: { data: Extract<BlockData, { block: "stage_table" }>; label: string }) {
  return (
    <table aria-label={label} className="w-full text-left text-sm">
      <thead>
        <tr className="border-b border-border text-xs text-muted">
          <th scope="col" className="py-1.5 pr-3 font-medium">Stage</th>
          <th scope="col" className="py-1.5 pr-3 font-medium">State</th>
          <th scope="col" className="py-1.5 font-medium">Note</th>
        </tr>
      </thead>
      <tbody>
        {data.stages.map((s, i) => (
          <tr key={i} className="border-b border-border last:border-0">
            <td className="py-1.5 pr-3">{s.stage}</td>
            <td className="py-1.5 pr-3">
              <span className="inline-block rounded-full bg-surface-2 px-2 py-0.5 text-xs font-medium leading-none text-accent">
                <span className="label-trim">{s.state}</span>
              </span>
            </td>
            <td className="py-1.5 text-muted">{s.note}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
