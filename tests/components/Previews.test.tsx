import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { PrPreview } from "../../src/components/previews";

const pr = { number: 12, title: "New grid", repo: "web", status: "completed" };

test("a pull request preview lists its reviewers with their votes", () => {
  render(<PrPreview {...pr} reviewers={[{ display_name: "Kim", vote: 10 }]} />);
  expect(screen.getByText("Completed")).toBeInTheDocument();
  expect(screen.getByText("Reviewers")).toBeInTheDocument();
  expect(screen.getByText(/Kim/)).toHaveTextContent("Kim — approved");
});

test("with no reviewers known it says nothing about them", () => {
  const { container } = render(<PrPreview {...pr} reviewers={[]} />);
  expect(container).not.toHaveTextContent(/reviewer/i);
});
