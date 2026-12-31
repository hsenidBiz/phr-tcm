import { expect, test } from "vitest";
import { browse, categories, rowsOf, showsCategories, type View } from "../../../src/screens/SkillFinder/browse";
import { kit, listing, official, pick } from "./fixtures";

const view = (over: Partial<View> = {}): View => ({ search: "", filter: "all", category: "", ...over });
const names = (rows: { name: string }[]) => rows.map((r) => r.name);

const data = listing({
  kits: [
    kit("dev-kit", ["Developer"], { skills: [{ name: "phx-debugger", summary: "Fixes.", description: "Fixes a Zebra bug." }] }),
    kit("ba-kit", ["BusinessAnalyst"], { installed: true }),
  ],
  picks: [pick("unslop", "heydamir")],
  official: [
    official("zulu", { title: "Zulu", category: "productivity", author: "Adobe" }),
    official("alpha", { title: "Alpha", category: null, installed: true, description: "Talks about a zulu." }),
    official("mike", { title: "Mike", category: "database" }),
  ],
});

test("order_is_kits_then_picks_then_anthropics_by_title", () => {
  expect(names(browse(rowsOf(data, null), view()))).toEqual(["dev-kit", "ba-kit", "unslop", "Alpha", "Mike", "Zulu"]);
});

test("each_row_has_its_own_key_and_the_role_marks_recommended", () => {
  const rows = rowsOf(data, "Developer");
  expect(new Set(rows.map((r) => r.key)).size).toBe(rows.length);
  expect(rows.filter((r) => r.recommended).map((r) => r.name)).toEqual(["dev-kit"]);
  expect(rowsOf(data, null).some((r) => r.recommended)).toBe(false);
});

test("search_covers_name_title_description_publisher_and_kit_skills", () => {
  const rows = rowsOf(data, null);
  const find = (search: string) => names(browse(rows, view({ search })));
  expect(find("  DEV-KIT ")).toEqual(["dev-kit"]);
  expect(find("adobe")).toEqual(["Zulu"]);
  expect(find("unslop blurb")).toEqual(["unslop"]);
  expect(find("phx-debugger")).toEqual(["dev-kit"]);
  expect(find("zebra")).toEqual(["dev-kit"]);
  expect(find("nothing at all")).toEqual([]);
});

test("name_matches_come_before_matches_elsewhere", () => {
  expect(names(browse(rowsOf(data, null), view({ search: "zulu" })))).toEqual(["Zulu", "Alpha"]);
});

test("the_filters", () => {
  const rows = rowsOf(data, null);
  const by = (filter: View["filter"]) => names(browse(rows, view({ filter })));
  expect(by("foundry")).toEqual(["dev-kit", "ba-kit"]);
  expect(by("picks")).toEqual(["unslop"]);
  expect(by("anthropic")).toEqual(["Alpha", "Mike", "Zulu"]);
  expect(by("added")).toEqual(["ba-kit", "Alpha"]);
});

test("categories_are_the_lists_own_then_other", () => {
  const rows = rowsOf(data, null);
  expect(categories(rows)).toEqual(["Database", "Productivity", "Other"]);
  expect(names(browse(rows, view({ category: "Productivity" })))).toEqual(["Zulu"]);
  expect(names(browse(rows, view({ filter: "anthropic", category: "Other" })))).toEqual(["Alpha"]);
  expect(categories(rowsOf(listing(), null))).toEqual([]);
});

test("a_category_only_counts_where_its_dropdown_shows", () => {
  expect(showsCategories("all")).toBe(true);
  expect(showsCategories("anthropic")).toBe(true);
  expect(showsCategories("foundry")).toBe(false);
  expect(names(browse(rowsOf(data, null), view({ filter: "picks", category: "Database" })))).toEqual(["unslop"]);
});
