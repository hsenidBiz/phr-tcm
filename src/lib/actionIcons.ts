/**
 * The app's button icon vocabulary: one intent, one icon, everywhere.
 *
 * Icons are named for what the button DOES, not for what they look like -
 * `IconSave`, not `IconCheck`. Two buttons that do the same thing then read
 * as the same import, and a screen that invents a second icon for an action
 * that already has one is obvious in review.
 *
 * They sit ALONGSIDE the label, never instead of it. An icon makes a button
 * quicker to FIND; only a small universal set (close, search, print) is
 * quicker to understand, and almost nothing here is in it. "Share for
 * review" has no glyph anyone would guess.
 *
 * Every use is `aria-hidden`: the label already names the action, so an
 * announced icon would only repeat it - and the accessible name stays
 * exactly what it was before icons existed.
 *
 * Size comes from the Button (`[&_svg]:size-*`), so call sites pass no
 * className.
 */
export {
  // Getting data in and out
  Import as IconImport,
  Download as IconExport,
  // Fetching something to this machine (the How To Use guide) - the same
  // arrow as exporting, named for what the button does.
  Download as IconDownload,
  ExternalLink as IconOpenInBrowser,
  Share2 as IconShare,
  Copy as IconCopy,
  FolderOpen as IconBrowse,
  FileText as IconReport,
  // Saving a report of a run as a file (Auto Test's Past runs) - a page with
  // a down arrow, since it writes a file rather than opening one to read.
  FileDown as IconExportReport,
  AppWindow as IconOpenWindow,
  // Putting generated cases into a PBI's upload queue.
  ListPlus as IconSendToQueue,

  // Making and changing things
  Plus as IconAdd,
  Check as IconConfirm,
  Pencil as IconEdit,
  Layers as IconBulkEdit,
  CaseSensitive as IconRename,
  Send as IconPost,
  // Setting what EVERY new item starts with, not editing this one. A pin
  // because the thing it opens fixes a value in place across cases.
  Pin as IconSetDefault,
  // Keeping a choice at the top of its list (a pinned board area). The
  // same picture as setting a default: a pin means this one stays put
  // where you can find it.
  Pin as IconPinToTop,
  // One step up or down in an ordered list: the keyboard's route to the
  // same move a drag makes.
  ArrowUp as IconMoveUp,
  ArrowDown as IconMoveDown,
  // Choosing the order a list of cases runs in, in one dialog: a numbered
  // list, because what it sets is which case comes first.
  ListOrdered as IconSetOrder,
  FolderPlus as IconNewSuite,
  // Copying selected cases into another suite: a folder with an arrow in.
  FolderInput as IconCopyToSuite,
  // Copying one case's script into another environment: a folder with an
  // arrow out. Bringing one in from another environment: an arrow in.
  FolderOutput as IconCopyToEnvironment,
  FolderInput as IconCopyFromEnvironment,
  // The one footer button that opens the copy menu: to or from another environment.
  ArrowLeftRight as IconCopyBetweenEnvironments,

  // Undoing and stopping
  Undo2 as IconUndo,
  X as IconCancel,
  ChevronsDownUp as IconCollapseAll,
  // The opposite of IconCollapseAll: every folded group or lane opens.
  ChevronsUpDown as IconExpandAll,
  // A map's view (the API Templates flow maps): closer, further away, and
  // back to the whole map in view. The zoom pair also sizes the Crystal
  // Reports page view.
  ZoomIn as IconZoomIn,
  ZoomOut as IconZoomOut,
  Maximize as IconResetView,
  // A diagram opened to cover the whole window, and back out of it.
  Maximize2 as IconFullScreen,
  Minimize as IconExitFullScreen,
  // Sizing a report's pages to the width of their view (Crystal Reports):
  // an arrow to each side, since what it fits is the width.
  MoveHorizontal as IconFitWidth,
  ArrowRightLeft as IconMoveToPbi,
  Eraser as IconClear,
  // Moving a Generator feature out of the way into its dated History: an archive box, since nothing is deleted.
  Archive as IconMoveToHistory,
  // Opening the list of every Generator feature, live and cleared.
  History as IconHistory,
  // The magnifier at the start of every search box (components/ui/search-input).
  Search as IconSearch,
  Trash2 as IconRemove,
  // Taking one database's saved login away while the database stays
  // (Manage databases): a person with a cross, since it is the sign-in
  // that goes, not the database.
  UserX as IconRemoveLogin,
  // Taking a note out of use while keeping it to bring back (Auto Test's
  // Known quirks) - an archive box, since nothing is deleted.
  Archive as IconRetire,
  ArchiveRestore as IconRestore,
  EyeOff as IconStopWatching,
  Square as IconStop,
  // Halting an assistant's script replay (Auto Test's Assistants card): a
  // circled stop, so it reads apart from IconStop, which ends a discovery.
  CircleStop as IconStopReplay,
  // One of an assistant's recent tool calls (Auto Test's Assistants card),
  // by how it stands: still running, worked, or did not.
  LoaderCircle as IconCallRunning,
  Check as IconCallDone,
  CircleAlert as IconCallFailed,
  Unplug as IconUnregister,
  // Wiping saved script FILES for a PBI's cases (Auto Test, dev builds only).
  FileX2 as IconClearScripts,
  // Wiping the saved run RECORDS and their screenshots (Auto Test, dev
  // builds only). `Eraser` is already IconClear for something else, so
  // this gets its own glyph rather than reusing that one.
  ListX as IconClearResults,
  // Taking a suspected-defect mark off an Auto Test case after looking into it:
  // a bug with a line through it, since the case itself stays untouched.
  BugOff as IconClearDefect,
  // Saying an edited test case needs no change to its Auto Test script.
  FileCheck as IconStillFits,
  // Marking an Auto Test case as one that passes and fails on its own (Flaky): a wave, since its results come and go.
  Waves as IconMarkFlaky,
  // Lifting a hold the user has manually verified is safe to lift - an
  // unlocked padlock, not a check mark, because nothing was confirmed BY
  // this app.
  Unlock as IconRelease,

  // Moving through a flow
  ChevronLeft as IconBack,
  ChevronRight as IconNext,
  ClipboardCheck as IconReview,
  Play as IconRun,
  // Watching a failed case's recorded video - the same triangle, named for
  // what the button does.
  Play as IconPlayVideo,
  // The player's own controls: pause, one step back or on, and opening or
  // folding a step's actions.
  Pause as IconPauseVideo,
  SkipBack as IconPreviousStep,
  SkipForward as IconNextStep,
  ChevronRight as IconShowActions,
  ChevronDown as IconHideActions,
  // Starting a run nobody has to sit in front of - a person picks IconRun.
  Bot as IconUnattended,
  // Carrying on with a run that paused at a reset point.
  StepForward as IconContinue,
  Flag as IconFinish,
  // The three verdicts a person gives a case in a run: named for the
  // verdict, not the glyph.
  CircleCheck as IconVerdictPassed,
  CircleX as IconVerdictFailed,
  Ban as IconVerdictBlocked,
  // Opening and folding a row's detail - the steps under a case in the
  // unattended run. One glyph per direction, named for the result.
  ChevronRight as IconShowSteps,
  ChevronDown as IconHideSteps,
  // The same pair on an Auto Test case card: its script, steps and files -
  // and on the Crystal Reports notes, for the fields and the other notes.
  ChevronRight as IconShowDetails,
  ChevronDown as IconHideDetails,
  // Returning to the case running now after scrolling the list away.
  LocateFixed as IconFollowRun,
  // Closing an unattended run's window while the run carries on: the
  // window shrinks away, and the title bar's pill brings it back.
  Minimize2 as IconRunInBackground,
  // The mark beside a step the run has already carried out.
  Check as IconStepDone,

  // Capturing evidence during a run
  Video as IconRecord,
  Scissors as IconSnip,
  ClipboardPaste as IconPasteImage,
  Paperclip as IconAttach,
  // Adding a wiki page as a spec reference - a plain link glyph, since the
  // button pastes a URL rather than picking a file.
  Link as IconWikiLink,

  // Sending a reviewed local result out to Azure DevOps. `Send` is already
  // IconPost (posting a comment) - this is a different action, so it gets
  // its own glyph rather than reusing that one for something else.
  SendHorizontal as IconSendResults,

  // The Modules page: the tree root and one tile per module.
  Blocks as IconModules,
  Zap as IconCore,
  Database as IconModuleDatabase,
  PenLine as IconModuleWritingStyle,
  CirclePlay as IconModuleAutoRun,
  Braces as IconModuleApiTemplates,
  FlaskConical as IconModulePlaywright,
  Sprout as IconModuleSeeder,

  // Re-reading a login's password from the environment's database table
  // (Accounts' Sync Database): a database with an arrow down.
  DatabaseArrowDown as IconFillFromDatabase,

  // The pipeline window: the environments a run was deployed to, the error
  // Azure DevOps attached to a step, and a step's log.
  Rocket as IconDeployments,
  AlertCircle as IconStepIssue,
  ScrollText as IconStepLog,

  // The one button that opens a list screen's filters.
  ListFilter as IconFilter,

  // Everything else
  // Opening the calendar to choose a date (DateField).
  CalendarDays as IconPickDate,
  LogIn as IconSignIn,
  // Open on a Waiting for you row: go to the thing that needs you.
  MoveRight as IconGoTo,
  RefreshCw as IconRefresh,
  Plug as IconRegister,
  Compass as IconTour,
  // Opening the bundled "How To Use" help site in the browser.
  BookOpen as IconHelp,
  Bug as IconBug,
  KanbanSquare as IconBoard,
  // The tester's own test accounts, and the project's way of signing in.
  Users as IconAccounts,
  KeyRound as IconRecipe,
  // The menu paths an unattended run follows to each module's screen.
  Route as IconModulePaths,
  // What the assistant's discovery has mapped of the live app, area by
  // area (Auto Test's Setup card) - a map, since what it opens is one.
  Map as IconDiscoveryMap,
  // The project's components: steps saved once that scripts use (Auto
  // Run's Setup card) - a puzzle piece, since each fits into a script.
  Puzzle as IconComponents,
  // The project's Known quirks: notes about how the application behaves
  // (Auto Test's Setup card) - a sticky note, since each is a short note.
  StickyNote as IconQuirks,
  // A project's Test files: the documents scripts and API templates upload
  // into the application (Auto Test's Setup card, the API Templates tab).
  Files as IconTestFiles,
  // Copying files from this machine into those Test files.
  FileUp as IconAddFiles,
  // What a Test file is, by its extension (the Test files dialog's groups).
  FileSpreadsheet as IconFileSpreadsheet,
  FileText as IconFileDocument,
  FileImage as IconFileImage,
  FileJson as IconFileData,
  FileArchive as IconFileArchive,
  File as IconFileOther,
  // The site a project's runs sign in to and start from (Auto Test's
  // Setup card) - a globe, since what it opens is a web address.
  Globe as IconSiteAddress,
  // Choosing something on a page by clicking it in the browser - a
  // recorded sign-in's signed-in check.
  MousePointerClick as IconPickOnPage,
  // Opening a screen's own settings (Auto Test's Settings button).
  Settings as IconSettings,
  // Opening the bundled game in Settings' optional extras.
  Gamepad2 as IconPlayGame,
  // The app's own mark, for the way BACK to the test case side - the
  // mode switch names its destination, so its icon has to as well.
  FlaskConical as IconTestCases,
  // A small button beside a name that reveals what the thing is for.
  Info as IconAbout,
  // A line that warns without stopping anything - the export dialog's
  // per-case warnings: the case still goes, the person just sees this first.
  TriangleAlert as IconWarning,
  // A ruling on a case card: the summary chip counting them.
  Gavel as IconRuling,
  // A person's ruling that they changed the environment to match the case.
  Wrench as IconDataFixed,
  // Showing and hiding a secret on screen (a repo test account's password):
  // an eye, open to show it and struck through to hide it again.
  Eye as IconShowSecret,
  EyeOff as IconHideSecret,
  // Hiding a Work Manager board column down to its rail: an eye struck
  // through, icon-only in the column header.
  EyeOff as IconHideColumn,
  // Showing a hidden column again: the open eye, on its collapsed strip.
  Eye as IconShowColumn,
  // The Playwright Overview's folder tree: a folder under the clone's
  // suites, and a feature in it (a folder of specs and test cases) - a
  // folder with code on it, since that is what a feature holds.
  Folder as IconRepoFolder,
  // The test suite in the top bar's chip (Auto Test's scope): a folder, as
  // Search Suites draws one.
  Folder as IconSuite,
  FolderCode as IconRepoFeature,
  // Seeing test case text formatted instead of as the Markdown typed (the
  // case editors' Preview toggle) - an eye, since it only shows what was
  // typed and changes none of it.
  Eye as IconPreview,
  // Auto Test's case card: look at a saved script, never change it from the
  // card. An eye, since the button only shows it.
  Eye as IconViewScript,
  // The summary chips over an open Auto Test case card: how many steps the
  // script has, who it runs as, where it works, and that it must not save.
  ListOrdered as IconScriptSteps,
  User as IconRunsAs,
  MapPin as IconScriptArea,
  Lock as IconMustNotSave,

  // The journey map. The step icons mark a step's kind (who acts, what the
  // system does, a fork, a good end, a refusal, an open question); the lane
  // pair folds a lane down to its title row or opens it again.
  User as IconStepHuman,
  ChevronDown as IconFoldLane,
  ChevronRight as IconUnfoldLane,
  // The mind map's branch toggle: the struck eye hides a branch's cases, the
  // open eye shows them again (a chevron there read as a dropdown).
  EyeOff as IconHideBranch,
  Eye as IconShowBranch,
  // The Skill Finder: one picture per kit and pick, one per kind of plugin in
  // Anthropic's list, a plain one for the rest, and the mark saying which Claude Code is in use.
  Building2 as IconKitOrgStandards,
  CodeXml as IconKitDev,
  ClipboardList as IconKitBa,
  Database as IconKitDba,
  Workflow as IconPickSuperpowers,
  Palette as IconPickUiUx,
  Paintbrush as IconPickUnslop,
  // What a plugin of Anthropic's list is for (SkillFinder/pluginKind).
  Database as IconKindDatabase,
  Activity as IconKindMonitoring,
  ShieldCheck as IconKindSecurity,
  Palette as IconKindDesign,
  Rocket as IconKindDeployment,
  FlaskConical as IconKindTesting,
  Bot as IconKindAutomation,
  GraduationCap as IconKindLearning,
  MapPin as IconKindLocation,
  Sigma as IconKindMath,
  ArrowRightLeft as IconKindMigration,
  ListChecks as IconKindProductivity,
  Braces as IconKindCodeIntel,
  GitPullRequest as IconKindSourceControl,
  CreditCard as IconKindPayments,
  Megaphone as IconKindSales,
  MessagesSquare as IconKindMessages,
  KanbanSquare as IconKindTracking,
  ChartColumn as IconKindData,
  Cloud as IconKindCloud,
  Smartphone as IconKindMobile,
  Globe as IconKindWeb,
  FileText as IconKindDocuments,
  BrainCircuit as IconKindAi,
  Package as IconPlugin,
  CircleCheck as IconSkillsReady,
} from "lucide-react";
