import DiagramImage from "./DiagramImage";
import MindMapKey from "./MindMapKey";
import { useMindmapView } from "./queries";

const LABEL = "Mind map of the test cases";

/**
 * The Design tab's mind map: the keyless drawing from Rust with its key in the
 * view's top bar. While that loads, or when it cannot be drawn, the published
 * test-cases.svg (key inside) is shown as before.
 */
export default function MindMapView({ org, feature, fileSvg }: { org: string; feature: string; fileSvg: string | undefined }) {
  const view = useMindmapView(org, feature);
  const svg = view.data?.svg;
  if (typeof svg === "string") {
    return <DiagramImage svg={svg} label={LABEL} toolbar={<MindMapKey items={view.data?.key ?? []} />} />;
  }
  return fileSvg === undefined ? null : <DiagramImage svg={fileSvg} label={LABEL} />;
}
