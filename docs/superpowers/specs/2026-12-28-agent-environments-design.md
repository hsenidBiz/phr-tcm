# The assistant switches environments and picks its own logins: design

Approved by the owner on 2026-12-28 ("Yes that is perfect, write up the plan and build!").

## Intent

The person switches environments by hand and adds or refreshes test logins by hand. An assistant working on Auto Test should do both itself, through TCM, without ever seeing a password.

## What it does

**Switching**
- The assistant lists the environments and switches to one by name. No tool creates, edits or deletes one.
- It may switch only TO an environment marked Test environment. The person still switches to any.
- Refused while a recording, a run, an API template or a signed-in or supervised browser is open (the person's own rules, `refuse_switch`), and while another assistant is working.
- The new environment's own switches apply. The app says on screen which assistant switched, and to what.
- A toggle, "Let the assistant switch environments", on by default. Rust enforces it; no tool changes it.

**Logins (test environments only)**
- Sync: refreshes the saved accounts' passwords from the environment's account table and answers counts only.
- Pick: searches the logins in that table and adds the chosen ones as accounts, with no approval step (owner's ruling). TCM reads and saves the passwords; the assistant sees usernames only.
- When the environment's database is not the one its last sync read, the assistant's sync is refused and left to the person.

**Passwords**
- `db_query` can read the password column today. TCM refuses assistant SQL that names it, or that selects everything from the account table.
- This stops the ordinary ways, and is not a complete guarantee: a view, a stored procedure or a synonym that hides the column is not seen.
- Passwords stay in the accounts file on this PC, as now. No new IPC call carries one.

## Approaches

1. **New tools over the functions the app already has (chosen).** Same rules as the person's buttons; little new logic.
2. Let `propose_accounts` add accounts directly. Rejected: it takes passwords from the assistant, and people rely on its approval step.
3. Give each tool call its own environment instead of switching. Rejected: every store, the bridge and the browser follow one active environment.

## Left to the builder

Internal names, and sentence wording where the plan does not fix it.
