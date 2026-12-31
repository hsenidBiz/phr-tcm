import { expect, test } from "vitest";
import { pluginKind } from "../../../src/screens/SkillFinder/pluginKind";

const of = (plugin: string, description = "", category: string | null = null) =>
  pluginKind({ plugin, name: plugin, description, category }).label;

test("the_kits_and_picks_are_known_by_name", () => {
  expect(of("org-standards")).toBe("Company standards");
  expect(of("dev-kit")).toBe("Developer tools");
  expect(of("ba-kit")).toBe("Business analysis");
  expect(of("dba-kit")).toBe("Database");
  expect(of("superpowers", "Brainstorming and code review.", "Development")).toBe("Ways of working");
  expect(of("ui-ux-pro-max")).toBe("Design");
  expect(of("unslop")).toBe("Interface clean-up");
});

test("a_specific_category_decides_whatever_the_words_say", () => {
  expect(of("a", "Payments and email.", "Database")).toBe("Database");
  expect(of("a", "", "Monitoring")).toBe("Monitoring");
  expect(of("a", "", "Security")).toBe("Security");
  expect(of("a", "", "Design")).toBe("Design");
  expect(of("a", "", "Deployment")).toBe("Deployment");
  expect(of("a", "", "Automation")).toBe("Automation");
  expect(of("a", "", "Learning")).toBe("Learning");
  expect(of("a", "", "Location")).toBe("Maps and places");
  expect(of("a", "", "Testing")).toBe("Testing");
  expect(of("a", "", "Math")).toBe("Maths");
  expect(of("a", "", "Migration")).toBe("Migration");
});

test("a_broad_category_is_narrowed_by_whole_words", () => {
  const dev = "Development";
  expect(of("zig-lsp", "Zig support.", dev)).toBe("Code intelligence");
  expect(of("a", "Deploy functions on AWS.", dev)).toBe("Cloud platform");
  expect(of("a", "Send invoices and take payments.", dev)).toBe("Payments and finance");
  expect(of("a", "Keep your CRM tidy.", "Productivity")).toBe("Sales and marketing");
  expect(of("a", "Read your team's email.", "Productivity")).toBe("Messages and meetings");
  expect(of("a", "Fill in PDF forms.", "Productivity")).toBe("Documents and files");
  expect(of("a", "Product analytics for your app.", "Productivity")).toBe("Data and analytics");
  expect(of("a", "Evaluate LLM answers.", dev)).toBe("AI models and agents");
  expect(of("a", "Web scraping at scale.", dev)).toBe("Web and browser");
  expect(of("a", "Ship React Native screens.", dev)).toBe("Mobile and games");
  expect(of("a", "Jira issues and sprints.", "Productivity")).toBe("Project tracking");
  expect(of("a", "Reviews your pull requests.", "Productivity")).toBe("Code review and source control");
  expect(of("a", "Finds vulnerabilities.", null)).toBe("Security");
});

test("the_name_wins_over_the_description", () => {
  expect(of("acme-security", "Invoices and payments.", "Development")).toBe("Security");
});

test("the_description_goes_by_what_it_says_first", () => {
  expect(of("a", "A database for sales and marketing teams.", "Productivity")).toBe("Database");
  expect(of("a", "Sales teams get a database.", "Productivity")).toBe("Sales and marketing");
});

test("a_part_of_a_word_or_a_word_everything_says_decides_nothing", () => {
  expect(of("digital-helper", "A Claude code agent tool with an API, MCP and data.", "Development")).toBe("Developer tools");
  expect(of("a", "Helps you get more done.", "Productivity")).toBe("Productivity");
});

test("what_cannot_be_told_is_a_plain_plugin", () => {
  expect(of("a", "Does things.", "Other")).toBe("Plugin");
  expect(of("a", "Does things.")).toBe("Plugin");
  expect(of("a", "Does things.", "Gardening")).toBe("Plugin");
  expect(of("a", "Sends email.", "Gardening")).toBe("Messages and meetings");
});

test("each_kind_has_its_own_picture", () => {
  const rows = ["Database", "Monitoring", "Security", "Design", "Testing", "Development", "Productivity", null].map((category) =>
    pluginKind({ plugin: "a", name: "a", description: "", category }),
  );
  expect(new Set(rows.map((k) => k.icon)).size).toBe(rows.length);
});

test("a_side_mention_does_not_decide", () => {
  const dev = "Development";
  expect(of("a", "Upgrades old code. Includes security hardening.", dev)).toBe("Developer tools");
  expect(of("a", "Design schemas and publish API documentation.", dev)).toBe("Developer tools");
  expect(of("a", "AI agent skills for a barcode SDK.", dev)).toBe("Developer tools");
  expect(of("pr-review-toolkit", "Comments, tests and type design.", "Productivity")).toBe("Code review and source control");
  expect(of("acme-docs", "Guides for Azure.", dev)).toBe("Documents and files");
});

test("a_plugin_its_own_words_describe_wrongly_is_put_right", () => {
  expect(of("lovable", "Works with database workflows.", "Development")).toBe("Developer tools");
  expect(of("tavily", "For AI applications.", "Development")).toBe("Web and browser");
});
