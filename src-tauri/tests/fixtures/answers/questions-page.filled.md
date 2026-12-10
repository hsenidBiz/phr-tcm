# Questions and answers

Documents: FRD 3, SDD 2. Last updated 2026-12-01.

Write your answer under each open question and name the document you updated. Leave the question numbers as they are.

## Summary

| No. | Question | For | Status |
|---|---|---|---|
| Q1 | Do half days count against the balance? | BA | Open |
| Q2 | Confirm the derived edge cases of Apply for leave | BA | Answered, document not updated |
| Q3 | Can a manager apply on someone's behalf? | BA | Closed |
| Q4 | Which service returns the leave balance? | Solution Engineer | Open |

## For the BA

### Q1. Do half days count against the balance?

| For | Status | Raised | On the diagram |
|---|---|---|---|
| BA | Open | 2026-12-01 | Apply for leave, step 2 |

| Source | What it says |
|---|---|
| UAC 1.2 | Leave is taken in whole days. |
| Solution 4.1 | The balance is stored in hours. |

Answer: Half days count as 0.5.  
\# Not a heading  
See UAC 1.2.

Answered by: Avin Alwis (BA)

Answered on: 2026-12-10

Document updated: FRD 4

### Q2. Confirm the derived edge cases of Apply for leave

| For | Status | Raised | On the diagram |
|---|---|---|---|
| BA | Answered, document not updated | 2026-12-01 | Apply for leave |

| No. | Edge case | UACs |
|---|---|---|
| EC3 | A request that starts on a public holiday | UAC 1.3 |
| EC4 | A request longer than the balance | UAC 1.2 |

Answer: Yes, both.  
EC3 only on weekdays.

Answered by: Kim Perera (BA)

Answered on: 2026-12-05

Document updated:

## For the Solution Engineer

### Q4. Which service returns the leave balance?

| For | Status | Raised | On the diagram |
|---|---|---|---|
| Solution Engineer | Open | 2026-12-01 | Not drawn |

| Source | What it says |
|---|---|
| Solution 4.1 | The balance is stored in hours. |

Answer: Use the leave balance service.

Answered by: Avin Alwis (BA)

Answered on: 2026-12-10

Document updated:

## Closed

### Q3. Can a manager apply on someone's behalf?

| For | Status | Raised | On the diagram |
|---|---|---|---|
| BA | Closed | 2026-11-20 | Not drawn |

| Source | What it says |
|---|---|
| UAC 1.4 | A manager applies for their team. |

Answer: Yes.

Answered by: Kim Perera (BA)

Answered on: 2026-11-21

Document updated: FRD 3
Closed on 2026-11-25. Now stated in UAC 1.4, FRD 3.
