import {
  IconKindAi,
  IconKindAutomation,
  IconKindCloud,
  IconKindCodeIntel,
  IconKindData,
  IconKindDatabase,
  IconKindDeployment,
  IconKindDesign,
  IconKindDocuments,
  IconKindLearning,
  IconKindLocation,
  IconKindMath,
  IconKindMessages,
  IconKindMigration,
  IconKindMobile,
  IconKindMonitoring,
  IconKindPayments,
  IconKindProductivity,
  IconKindSales,
  IconKindSecurity,
  IconKindSourceControl,
  IconKindTesting,
  IconKindTracking,
  IconKindWeb,
  IconKitBa,
  IconKitDba,
  IconKitDev,
  IconKitOrgStandards,
  IconPickSuperpowers,
  IconPickUiUx,
  IconPickUnslop,
  IconPlugin,
} from "../../lib/actionIcons";
import type { SkillRow } from "./browse";

export interface PluginKind {
  icon: typeof IconPlugin;
  /** What the picture means, in plain words. */
  label: string;
}

const kind = (icon: PluginKind["icon"], label: string): PluginKind => ({ icon, label });

const DATABASE = kind(IconKindDatabase, "Database");
const MONITORING = kind(IconKindMonitoring, "Monitoring");
const SECURITY = kind(IconKindSecurity, "Security");
const DESIGN = kind(IconKindDesign, "Design");
const DEPLOYMENT = kind(IconKindDeployment, "Deployment");
const TESTING = kind(IconKindTesting, "Testing");
const WEB = kind(IconKindWeb, "Web and browser");
const DEVELOPMENT = kind(IconKitDev, "Developer tools");
const UNKNOWN = kind(IconPlugin, "Plugin");

/** The kits and picks TCM recommends, by plugin name. */
const KNOWN: Record<string, PluginKind> = {
  "org-standards": kind(IconKitOrgStandards, "Company standards"),
  "dev-kit": kind(IconKitDev, "Developer tools"),
  "ba-kit": kind(IconKitBa, "Business analysis"),
  "dba-kit": kind(IconKitDba, "Database"),
  superpowers: kind(IconPickSuperpowers, "Ways of working"),
  "ui-ux-pro-max": kind(IconPickUiUx, "Design"),
  unslop: kind(IconPickUnslop, "Interface clean-up"),
};

/** Categories that already say what a plugin is for. */
const CATEGORIES: Record<string, PluginKind> = {
  database: DATABASE,
  monitoring: MONITORING,
  security: SECURITY,
  design: DESIGN,
  deployment: DEPLOYMENT,
  testing: TESTING,
  automation: kind(IconKindAutomation, "Automation"),
  learning: kind(IconKindLearning, "Learning"),
  location: kind(IconKindLocation, "Maps and places"),
  math: kind(IconKindMath, "Maths"),
  migration: kind(IconKindMigration, "Migration"),
};

/** What a plugin of a broad category, or none, gets when no words narrow it. */
const GENERAL: Record<string, PluginKind> = {
  development: DEVELOPMENT,
  productivity: kind(IconKindProductivity, "Productivity"),
};

/**
 * Narrower kinds, told by whole words. The order settles ties: the first
 * kind here wins a name that fits two. Words nearly every description has
 * (code, agent, data, tool, API, MCP) stay out - a wrong picture is worse
 * than a general one.
 */
const WORDS: [PluginKind, RegExp][] = [
  [kind(IconKindCodeIntel, "Code intelligence"), words("lsp|language server|code intelligence|code search|codebase navigation")],
  [kind(IconKindSourceControl, "Code review and source control"), words("code review|pr[- ]review|pull requests?|git commit|github|gitlab|commits?|merge requests?")],
  [SECURITY, words("(?<=-)security|security(?=-| scanning| risks?| review)|vulnerabilit(?:y|ies)|sast|dast|sso")],
  [
    kind(IconKindPayments, "Payments and finance"),
    words("payments?|invoices?|financial|finance|in-app purchases?|cap tables?|investors?|stablecoins?|paypal|stripe|mercado ?pago|quickbooks"),
  ],
  [kind(IconKindSales, "Sales and marketing"), words("crm|sales|marketing|b2b|prospect(?:ing)?|leads|email addresses|campaigns?|seller|outreach|gtm|social media")],
  [kind(IconKindMessages, "Messages and meetings"), words("e-?mails?|slack|discord|telegram|imessage|messaging|meetings?|sms|zoom|customer support")],
  [kind(IconKindTracking, "Project tracking"), words("project management|issue tracking|jira|asana|linear|project status")],
  [MONITORING, words("observability|telemetry|incidents?|session replays?|error tracking")],
  [DATABASE, words("databases?|sql|postgres(?:ql)?|mysql|sqlite|snowflake")],
  [
    kind(IconKindData, "Data and analytics"),
    words("analytics|data engineer(?:s|ing)?|data pipelines?|data lake|data catalog|datasets?|warehouse|etl|business intelligence|business data|data sources"),
  ],
  [
    kind(IconKindCloud, "Cloud platform"),
    words("aws|azure|google cloud|cloud platform|serverless|netlify|cloudflare|terraform|infrastructure-as-code"),
  ],
  [kind(IconKindMobile, "Mobile and games"), words("react native|mobile|xcode|android|unity|unreal|game development")],
  [WEB, words("browser|web search|web data|web scraping|crawl(?:ing)?|wordpress")],
  [DESIGN, words("figma|canva|ui theme|frontend interfaces|frontend ui|backdrops")],
  [kind(IconKindDocuments, "Documents and files"), words("(?<=-)docs|documents?|documentation (?:sites?|lookup)|pdf|docx|folders?|dropbox")],
  [kind(IconKindAi, "AI models and agents"), words("ai agents?(?! skills)|ai models?|ai applications?|agent sdk|llms?|inference|model training|evaluations")],
  [TESTING, words("end-to-end testing|performance testing|feature flags?")],
];

function words(alternatives: string): RegExp {
  return new RegExp(`\\b(?:${alternatives})\\b`, "i");
}

/** Plugins whose own words lead to the wrong kind. */
const CORRECTED: Record<string, PluginKind> = {
  lovable: DEVELOPMENT,
  "mattpocock-skills": DEVELOPMENT,
  playground: DEVELOPMENT,
  "qt-development-skills": DEVELOPMENT,
  tavily: WEB,
};

/** The kind the name says, else the one the description says first. */
function fromWords(name: string, description: string): PluginKind | undefined {
  const named = WORDS.find(([, re]) => re.test(name));
  if (named) return named[0];
  let first: PluginKind | undefined;
  let at = Infinity;
  for (const [k, re] of WORDS) {
    const found = re.exec(description)?.index;
    if (found !== undefined && found < at) [first, at] = [k, found];
  }
  return first;
}

/** What a plugin is for, so its picture can say it. */
export function pluginKind(row: Pick<SkillRow, "plugin" | "name" | "description" | "category">): PluginKind {
  const category = row.category?.toLowerCase() ?? "";
  return (
    KNOWN[row.plugin] ??
    CATEGORIES[category] ??
    CORRECTED[row.plugin] ??
    fromWords(`${row.plugin} ${row.name}`, row.description) ??
    GENERAL[category] ??
    UNKNOWN
  );
}
