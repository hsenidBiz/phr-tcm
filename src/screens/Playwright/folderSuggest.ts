// Folder suggestions for Export to Playwright.
//
// suggestFolder: a case with no folder of its own goes to its area's folder,
// but the clone often has a folder named for what the case is about (a
// sibling of the area's, or one inside it). When a case's title names exactly
// one such folder, the dialog offers it.
//
// suggestMember: an area that is a group of folders needs a member picked for
// each case. The sections the case clicks open come first, then its title.

/** Lower-case words of a name or title: split on anything that is not a
 * letter or digit, and on camelCase boundaries (`ratingMethods`, `DWPreview`). */
function words(text: string): string[] {
  return text
    .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
    .replace(/([A-Z]+)([A-Z][a-z])/g, "$1 $2")
    .toLowerCase()
    .split(/[^a-z0-9]+/)
    .filter(Boolean);
}

const trimSlashes = (p: string) => p.trim().replace(/[\s/]+$/, "");
const parentOf = (p: string) => p.split("/").slice(0, -1).join("/");
const lastOf = (p: string) => p.split("/").pop() ?? "";

/** A text's words, with a test for whether a name's word is among them
 * (singular and plural count as the same word). */
function wordsOf(text: string): (w: string) => boolean {
  const inText = new Set(words(text));
  return (w) => inText.has(w) || inText.has(`${w}s`) || (w.endsWith("s") && inText.has(w.slice(0, -1)));
}

/**
 * Which of the candidates (each a list of its own words) a text names: the
 * one whose words are all in the text, the most words winning. `tied` is true
 * when two such candidates have the most words.
 */
function pickBest(owns: string[][], text: string): { index: number | null; tied: boolean } {
  const has = wordsOf(text);
  let index: number | null = null;
  let bestScore = 0;
  let tied = false;
  owns.forEach((own, i) => {
    if (own.length === 0 || !own.every(has)) return;
    if (own.length > bestScore) {
      index = i;
      bestScore = own.length;
      tied = false;
    } else if (own.length === bestScore) {
      tied = true;
    }
  });
  return { index: tied ? null : index, tied };
}

/**
 * The clone's folder a case's title points at, or null. Candidates are the
 * clone's feature paths inside the area's folder or beside it (same parent),
 * never the area's own. A candidate matches when every word of its last
 * folder name - less the words all candidates share, the words of the area's
 * own folder name, and one-letter words - is a word of the title (singular or
 * plural). The candidate with the most words wins; a tie is ambiguous and
 * suggests nothing.
 */
export function suggestFolder(title: string, areaFolder: string, featurePaths: string[]): string | null {
  const area = trimSlashes(areaFolder);
  if (!area) return null;
  const candidates = [...new Set(featurePaths.map(trimSlashes))].filter(
    (p) => p !== "" && p !== area && (p.startsWith(`${area}/`) || parentOf(p) === parentOf(area)),
  );
  if (candidates.length === 0) return null;

  const names = candidates.map((p) => [...new Set(words(lastOf(p)))]);
  // A prefix every folder carries (`dw`) says nothing about which one is meant.
  // With a single candidate there is nothing to compare, so all its words count.
  const shared = candidates.length > 1 ? names[0].filter((w) => names.every((n) => n.includes(w))) : [];
  // Nor does the area's own name: `DW-goal-groups` beside `DW-competencies`
  // is told apart by `goal groups`.
  const areaWords = words(lastOf(area));
  const owns = names.map((n) => n.filter((w) => w.length > 1 && !shared.includes(w) && !areaWords.includes(w)));
  const { index } = pickBest(owns, title);
  return index === null ? null : candidates[index];
}

export type MemberSuggestion = { member: string; from: "section" | "title" };

/**
 * The member of a group of folders a case belongs in, or null. `members` is
 * every name the group lists; `present` is the names the clone has (compared
 * case-insensitively), and only those can be returned, spelled as in
 * `members`.
 *
 * Words found in more than half of the members, and in at least two, are
 * common and dropped, as are one-letter words; a member left with none keeps
 * all its words of two or more letters. Each section click is tried in order:
 * the first that matches any member decides, and a tie there skips to the
 * title. Then the title.
 */
export function suggestMember(
  sectionClicks: string[],
  title: string,
  members: string[],
  present: string[],
): MemberSuggestion | null {
  const names = members.map((m) => [...new Set(words(m))]);
  const common = new Set(
    [...new Set(names.flat())].filter((w) => {
      const n = names.filter((own) => own.includes(w)).length;
      return n >= 2 && n * 2 > members.length;
    }),
  );
  const owns = names.map((n) => {
    const own = n.filter((w) => w.length > 1 && !common.has(w));
    return own.length > 0 ? own : n.filter((w) => w.length > 1);
  });
  // Absent members are blanked rather than removed so the common words, and
  // the indexes, stay as they are with every member counted.
  const here = new Set(present.map((p) => p.toLowerCase()));
  const usable = owns.map((own, i) => (here.has(members[i].toLowerCase()) ? own : []));

  for (const click of sectionClicks) {
    const { index, tied } = pickBest(usable, click);
    if (index !== null) return { member: members[index], from: "section" };
    if (tied) break;
  }
  const { index } = pickBest(usable, title);
  return index === null ? null : { member: members[index], from: "title" };
}
