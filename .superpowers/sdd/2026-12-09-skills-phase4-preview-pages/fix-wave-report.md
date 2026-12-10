# Fix wave report (Skills Phase 4 preview pages)

| Finding | Fix | Test |
|---|---|---|
| I1 | `MAX_SPEC_BYTES` 524288 -> 49152; tool description "At most 48 KB per spec (put long text and drawings in workspace files)"; plan amended (lines 127, 149, 270, 307, 490, 516) | `skill_page_spec::a_spec_at_the_size_cap_still_fits_the_bridge_request_cap` (65536 asserted locally; the bridge buffer is an inline literal); size test and tool-description test updated |
| I2 | `{id,title}` held when the dialog opens; Remove removes that id; selection pinned to a listed page; dialog resets when its page leaves the list; Remove disabled while pending | index.test: new-page-sorts-first, no reopen after empty list, disabled while pending |
| I3 | `PageRenderer key=page id`; sections keyed `${i}:${block}`; ConfirmDialog/ReviewPanel keyed on their content | index.test: answers do not carry across pages; blocks.test: changed question starts unanswered |
| 4 | List refreshed first, then the page query is dropped (mutation and sync hook) | index.test (screen remove, assistant removal); hooks test updated plus drop test |
| 5 | Tests for selection kept across refresh, read error sentence | index.test |
| 6 | "Send note" -> "Save answer" | blocks.test |
| 7 | Index keys/selection in FilePicker, index keys for case tags | blocks.test duplicate names |
| 8 | Title falls back to id in list row and Remove dialog | index.test |
| 9 | `static WRITE: Mutex<()>` in `page_store`, held across check/count/write and the delete (released before listeners are told) | `skill_page_store::concurrent_defines_cannot_pass_the_cap` (80 threads, exactly 50 saved) |
| 10 | DiagramArea sizes from `svgSize(svg)` (width/height on the img), natural size only as fallback | blocks.test viewBox-only |

Gates: `cargo test --test suite skill_page` 51 passed; vitest SkillPreviews + hooks + ui-consistency 81 passed; `tsc --noEmit` clean. No signature exposed to the webview changed, so no bindings regeneration.
