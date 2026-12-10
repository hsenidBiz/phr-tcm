import type { Profile, ProfileInfo } from "../../bindings";
import { cn } from "../../lib/cn";

export default function ProfilePicker({ profiles, value, onChange }: { profiles: ProfileInfo[]; value: Profile | null; onChange: (p: Profile) => void }) {
  return (
    <div role="radiogroup" aria-label="Profile" className="flex flex-wrap gap-2">
      {profiles.map((p) => (
        <button
          key={p.profile}
          type="button"
          role="radio"
          aria-checked={p.profile === value}
          onClick={() => onChange(p.profile)}
          className={cn(
            "rounded-full border px-3 py-1.5 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-accent",
            p.profile === value ? "border-accent bg-accent-soft text-accent" : "border-border text-muted hover:border-accent hover:text-text",
          )}
        >
          {p.label}
        </button>
      ))}
    </div>
  );
}
