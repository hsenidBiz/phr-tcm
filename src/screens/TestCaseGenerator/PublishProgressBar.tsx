import ScanProgress from "../../components/ScanProgress";
import { usePublishProgress } from "./usePublishProgress";

const LABELS = {
  files: "Uploading files to the wiki",
  pages: "Updating the wiki pages",
  comment: "Posting the task comment",
  done: "Finishing the upload",
} as const;

/** Where the publish question was: a bar while that feature's publish writes to the wiki. */
export default function PublishProgressBar({ feature }: { feature: string | null }) {
  const now = usePublishProgress(feature);
  if (!now) return null;
  return (
    <section aria-label="Upload to the wiki" className="rounded-md border border-accent bg-accent-soft p-3">
      <ScanProgress label={LABELS[now.step]} done={now.done} total={now.total} />
    </section>
  );
}
