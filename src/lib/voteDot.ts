/** ADO reviewer votes: 10 approved, 5 approved w/ suggestions, 0 waiting,
 * -5 waiting for author, -10 rejected. */
export function voteDot(vote: number): { cls: string; label: string } {
  if (vote >= 5) return { cls: "bg-success", label: "approved" };
  if (vote === -5) return { cls: "bg-warning", label: "waiting for author" };
  if (vote <= -10) return { cls: "bg-danger", label: "rejected" };
  return { cls: "bg-border-strong", label: "no vote yet" };
}
