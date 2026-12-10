# Test cases: Document upload

Requirement V.1.0. Solution design V.0.3. Test analysis of 2026-12-02. Drawn 2026-12-04.

The map of these test cases is in [test-design.md](test-design.md).

## Common preconditions

These apply to every test case.

1. The Documents module is active. (Knowledge Documents behaviour brief BEH-002)
2. The tester is signed in as an employee whose user group can see the Documents menu. (Code Documents/Menu/menu.config)

## Sources

| Source | What it is |
|---|---|
| UAC | The requirement, requirement/Requirement.md, V.1.0. It decides the expected results. |
| Solution | The solution design, solution/Solution-design.md, V.0.3. It gives labels, messages and limits. |
| Code | The product's source code, D:/product/src, branch main, commit 4f2a9c1. It gives navigation, access, settings, save rules and how the built screens behave. |
| Knowledge | The knowledge source "Product knowledge base", a connector. It gives what the code does not show. |
| Edge case | The test analysis, test-analysis/test-analysis.md. It lists the edge cases of each journey with their labels. |

## Conflicts between the sources

The expected result follows the requirement. Each conflict needs an answer before the test case is run.

| Test case | Conflict |
|---|---|
| TC05 | UAC 1.3 gives the message "The file is too large." Solution 3.2 gives "File exceeds the 10 MB limit." Open question Q2. |

## Upload a file

### Upload area

#### TC01. Document upload | My Documents | Verify the upload area and its hint are shown

- Test scenario: The Documents page shows the upload area with the allowed types and the size limit.
- Kind: positive. Priority: 3. UACs: UAC 1.1.
- Tags: functional, To Be Automated, RTM/UAC 1.1, Employee Documents, document-upload, my-documents.
- Preconditions: the common preconditions.
- Sources: Solution 3.1, Code Documents/Views/MyDocuments.cshtml.

| Step | Action | Expected result |
|---|---|---|
| 1 | In the main menu, open "Documents", then "My Documents". | The "My Documents" page should open. |
| 2 | Look at the upload area. | The text "Drop a file here or click to browse" should be shown with the hint "PDF or DOCX, up to 10 MB". |

### File type

#### TC02. Document upload | My Documents | Verify a PDF or DOCX file is accepted with its name shown

- Test scenario: A file of each allowed type is accepted and its name is shown.
- Kind: positive. Priority: 1. UACs: UAC 1.2, UAC 1.4.
- Tags: functional, smoke, regression, To Be Automated, RTM/UAC 1.2, RTM/UAC 1.4, Employee Documents, document-upload, my-documents.
- Preconditions: the common preconditions.
- Sources: Solution 3.2.

| Step | Action | Expected result |
|---|---|---|
| 1 | In the main menu, open "Documents", then "My Documents". | The "My Documents" page should open. |
| 2 | Click the upload area and choose a PDF file of about 1 MB. | The file name should be shown in place of the upload area. |
| 3 | Click "Remove" beside the file name. | The file name should no longer be shown. The upload area should be shown again. |
| 4 | Click the upload area and choose a DOCX file of about 1 MB. | The file name should be shown in place of the upload area. |

#### TC03. Document upload | My Documents | Verify a file of another type, such as XLSX, is rejected

- Test scenario: A file of a type that is not allowed is rejected.
- Kind: negative. Priority: 2. UACs: UAC 1.2.
- Tags: functional, regression, To Be Automated, RTM/UAC 1.2, Employee Documents, document-upload, my-documents.
- Preconditions: the common preconditions.
- Sources: Solution 3.2.

| Step | Action | Expected result |
|---|---|---|
| 1 | In the main menu, open "Documents", then "My Documents". | The "My Documents" page should open. |
| 2 | Click the upload area and choose an XLSX file of about 1 MB. | The error "Only PDF and DOCX files are allowed." should be shown. No file name should be shown. |

### File size

#### TC04. Document upload | My Documents | Verify a file at and just under 10 MB is accepted

- Test scenario: A file at the size limit and a file one byte under it are accepted.
- Kind: edge. Priority: 2. UACs: UAC 1.3, UAC 1.4.
- Tags: functional, To Be Automated, RTM/UAC 1.3, RTM/UAC 1.4, Employee Documents, document-upload, my-documents.
- Preconditions: the common preconditions, and:
    - The upload size limit is set to 10 MB. (Code Documents/Settings/upload-settings.json)
- Sources: Solution 3.2, Code Documents/Settings/upload-settings.json.

| Step | Action | Expected result |
|---|---|---|
| 1 | In the main menu, open "Documents", then "My Documents". | The "My Documents" page should open. |
| 2 | Click the upload area and choose a PDF file of 10,485,759 bytes. | The file name should be shown in place of the upload area. |
| 3 | Click "Remove" beside the file name. | The file name should no longer be shown. The upload area should be shown again. |
| 4 | Click the upload area and choose a PDF file of exactly 10,485,760 bytes. | The file name should be shown in place of the upload area. |

#### TC05. Document upload | My Documents | Verify a file one byte over 10 MB is rejected

- Test scenario: A file one byte over the size limit is rejected.
- Kind: negative. Priority: 2. UACs: UAC 1.3.
- Tags: functional, regression, RTM/UAC 1.3, Employee Documents, document-upload, my-documents.
- Preconditions: the common preconditions, and:
    - The upload size limit is set to 10 MB. (Code Documents/Settings/upload-settings.json)
- Sources: Solution 3.2, Code Documents/Settings/upload-settings.json.

| Step | Action | Expected result |
|---|---|---|
| 1 | In the main menu, open "Documents", then "My Documents". | The "My Documents" page should open. |
| 2 | Click the upload area and choose a PDF file of 10,485,761 bytes. | The error "The file is too large." should be shown. No file name should be shown. |

Note: Conflict. UAC 1.3 gives the message "The file is too large." Solution 3.2 gives "File exceeds the 10 MB limit." Open question Q2. Not automated. The message to check waits for the answer to Q2.

### Remove and keep

#### TC06. Document upload | My Documents | Verify Remove brings back the upload area

- Test scenario: Removing the chosen file brings back the empty upload area.
- Kind: positive. Priority: 3. UACs: UAC 1.6.
- Tags: functional, To Be Automated, RTM/UAC 1.6, Employee Documents, document-upload, my-documents.
- Preconditions: the common preconditions.
- Sources: Solution 3.3.

| Step | Action | Expected result |
|---|---|---|
| 1 | In the main menu, open "Documents", then "My Documents". | The "My Documents" page should open. |
| 2 | Click the upload area and choose a PDF file of about 1 MB. | The file name should be shown in place of the upload area. |
| 3 | Click "Remove" beside the file name. | The file name should no longer be shown. The upload area should be shown again. |

#### TC07. Document upload | My Documents | Verify the file is kept after going back a step

- Test scenario: The chosen file is still there when the employee comes back from the next step.
- Kind: edge. Priority: 3. UACs: UAC 1.5.
- Tags: functional, regression, To Be Automated, RTM/UAC 1.5, Employee Documents, document-upload, my-documents.
- Preconditions: the common preconditions.
- Sources: Edge case EC1, Solution 3.4, Knowledge Documents behaviour brief BEH-019.

| Step | Action | Expected result |
|---|---|---|
| 1 | In the main menu, open "Documents", then "My Documents". | The "My Documents" page should open. |
| 2 | Click the upload area and choose a PDF file of about 1 MB. | The file name should be shown in place of the upload area. |
| 3 | Click "Continue". | The "Details" step should open. |
| 4 | Click "Back". | The upload step should open. The same file name should be shown. |

## Past uploads

### Upload list

#### TC08. Document upload | My Documents | Verify past uploads are listed, newest first

- Test scenario: Earlier uploads of the employee are listed with the newest at the top.
- Kind: positive. Priority: 2. UACs: UAC 1.7.
- Tags: functional, smoke, regression, To Be Automated, RTM/UAC 1.7, Employee Documents, document-upload, my-documents.
- Preconditions: the common preconditions, and:
    - The employee has at least two earlier uploads, made on different days.
- Sources: Solution 4.1, Code Documents/Views/PastUploads.cshtml.

| Step | Action | Expected result |
|---|---|---|
| 1 | In the main menu, open "Documents", then "Past Uploads". | The "Past Uploads" page should open. |
| 2 | Look at the list. | Each earlier upload should have its file name and upload date. The newest upload should be at the top. |

#### TC09. Document upload | My Documents | Verify the list is empty with no past upload

- Test scenario: An employee with no earlier upload sees an empty list.
- Kind: edge. Priority: 3. UACs: UAC 1.7.
- Tags: functional, RTM/UAC 1.7, Employee Documents, document-upload, my-documents.
- Preconditions: the common preconditions, and:
    - The employee has no earlier upload.
- Sources: Edge case EC2, Solution 4.1.

| Step | Action | Expected result |
|---|---|---|
| 1 | In the main menu, open "Documents", then "Past Uploads". | The "Past Uploads" page should open. |
| 2 | Look at the list. | No upload should be listed. |

Note: No source gives the text shown for an empty list. Derived edge case EC2, in Q4. Not automated. The text to check waits for the answer to Q4.
