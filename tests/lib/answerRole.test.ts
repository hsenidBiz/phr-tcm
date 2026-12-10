import { beforeEach, expect, test } from "vitest";
import { ANSWER_ROLE_KEY, answerRoleSnapshot, setAnswerRole } from "../../src/lib/answerRole";

beforeEach(() => localStorage.clear());

test("the role is remembered, and anything else reads as none", () => {
  expect(answerRoleSnapshot()).toBeNull();
  setAnswerRole("solution_engineer");
  expect(answerRoleSnapshot()).toBe("solution_engineer");
  setAnswerRole("ba");
  expect(answerRoleSnapshot()).toBe("ba");
  localStorage.setItem(ANSWER_ROLE_KEY, "admin");
  expect(answerRoleSnapshot()).toBeNull();
  setAnswerRole(null);
  expect(localStorage.getItem(ANSWER_ROLE_KEY)).toBeNull();
});
