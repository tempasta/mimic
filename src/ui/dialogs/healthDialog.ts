// Health check report: issue count, issue list or healthy message.

import { button, el } from "../../lib/dom";
import { openModal } from "./modal";

export function openHealthDialog(title: string, issues: string[]): void {
  const hasIssues = issues.length > 0;
  const list = el("div", { class: "dialog-issues" });
  for (const issue of hasIssues ? issues : ["All checks passed."]) {
    list.appendChild(
      el(
        "div",
        { class: `dialog-issue ${hasIssues ? "" : "dialog-issue-ok"}` },
        el("span", { text: hasIssues ? "-" : "OK" }),
        el("span", { text: issue }),
      ),
    );
  }
  const handle = openModal({
    title,
    size: "md",
    body: [
      hasIssues
        ? el("div", {
            class: "dialog-status-line err",
            text: `${issues.length} issue(s) found`,
          })
        : el("div", {
            class: "dialog-status-line ok",
            text: "No issues found. This macro looks healthy.",
          }),
      list,
    ],
    footer: null,
    onEnter: () => handle.close(),
  });
  handle.setFooter(
    button("Close", () => handle.close(), { variant: "ghost", iconName: "x" }),
  );
}
