import DiagramImage from "./DiagramImage";
import { useWorkspaceFile } from "./queries";

/** A workspace SVG drawn as the picture it is (never inline markup). */
export default function Chart({ org, feature, path, label }: { org: string; feature: string; path: string; label: string }) {
  const read = useWorkspaceFile(org, feature, path);
  if (read.isError) return <p className="text-sm text-danger">{read.error.message}</p>;
  return read.data !== undefined ? <DiagramImage svg={read.data} label={label} /> : null;
}
