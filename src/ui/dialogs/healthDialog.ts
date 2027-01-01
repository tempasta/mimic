// Health check report: issue count, issue list, optional structured fix
// proposals with confirm/cancel apply.

import { errorMessage, invokeCmd } from "../../api";
import { button, el } from "../../lib/dom";
import { toast } from "../toast";
import { openModal } from "./modal";

export interface HealthDialogContext {
  profileName: string;
  macroName: string;
}

export interface HealthProposal {
  id: string;
  kind: string;
  title: string;
  description: string;
  current_value: string;
  target_value: string;
}

export interface HealthResolutionResult {
  applied: boolean;
  message: string;
  remaining_issues: string[];
}

type ResolveNotice = { level: "ok" | "err"; text: string } | null;

export function openHealthDialog(
  title: string,
  issues: string[],
  context?: HealthDialogContext,
): void {
  let currentIssues = [...issues];
  let proposals: HealthProposal[] | null = null;
  let busy = false;
  let notice: ResolveNotice = null;

  const handle = openModal({
    title,
    size: "md",
    body: [],
    footer: null,
    onEnter: () => handle.close(),
  });

  function applyProposal(proposal: HealthProposal): void {
    if (!context || busy) {
      return;
    }
    busy = true;
    notice = null;
    render();
    void invokeCmd<HealthResolutionResult>("apply_health_proposal", {
      profile_name: context.profileName,
      macro_name: context.macroName,
      proposal_id: proposal.id,
    })
      .then((result) => {
        currentIssues = [...result.remaining_issues];
        proposals = null;
        notice = { level: result.applied ? "ok" : "err", text: result.message };
        if (result.applied) {
          toast(result.message, "success");
        } else {
          toast(result.message, "warning");
        }
      })
      .catch((error: unknown) => {
        notice = { level: "err", text: `Could not apply fix: ${errorMessage(error)}` };
        toast(notice.text, "error");
      })
      .finally(() => {
        busy = false;
        if (handle.isOpen()) {
          render();
        }
      });
  }

  function loadProposals(): void {
    if (!context || busy) {
      return;
    }
    busy = true;
    notice = null;
    render();
    void invokeCmd<HealthProposal[]>("health_check_proposals", {
      profile_name: context.profileName,
      macro_name: context.macroName,
    })
      .then((items) => {
        proposals = items;
        if (items.length === 0) {
          notice = {
            level: "err",
            text: "No automatic fixes are available for these issues.",
          };
        }
      })
      .catch((error: unknown) => {
        proposals = null;
        notice = {
          level: "err",
          text: `Automatic fixes are not available: ${errorMessage(error)}`,
        };
      })
      .finally(() => {
        busy = false;
        if (handle.isOpen()) {
          render();
        }
      });
  }

  function render(): void {
    const hasIssues = currentIssues.length > 0;
    const list = el("div", { class: "dialog-issues" });
    for (const issue of hasIssues ? currentIssues : ["All checks passed."]) {
      list.appendChild(
        el(
          "div",
          { class: `dialog-issue ${hasIssues ? "" : "dialog-issue-ok"}` },
          el("span", { text: hasIssues ? "-" : "OK" }),
          el("span", { text: issue }),
        ),
      );
    }
    const body: HTMLElement[] = [
      hasIssues
        ? el("div", {
            class: "dialog-status-line err",
            text: `${currentIssues.length} issue(s) found`,
          })
        : el("div", {
            class: "dialog-status-line ok",
            text: "No issues found. This macro looks healthy.",
          }),
      list,
    ];
    if (notice) {
      body.push(
        el("div", {
          class: `dialog-resolve-notice ${notice.level}`,
          text: notice.text,
        }),
      );
    }
    if (proposals && proposals.length > 0) {
      const proposalList = el("div", { class: "dialog-proposals" });
      for (const proposal of proposals) {
        const values = el(
          "div",
          { class: "dialog-proposal-values" },
          el("span", { class: "dialog-proposal-current", text: proposal.current_value }),
          el("span", { text: "->" }),
          el("span", { class: "dialog-proposal-target", text: proposal.target_value }),
        );
        const actions = el(
          "div",
          { class: "dialog-proposal-actions" },
          button("Apply", () => applyProposal(proposal), {
            variant: "primary",
            iconName: "check",
            disabled: busy,
          }),
          button(
            "Cancel",
            () => {
              proposals = null;
              render();
            },
            { variant: "ghost", iconName: "x", disabled: busy },
          ),
        );
        proposalList.appendChild(
          el(
            "div",
            { class: "dialog-proposal" },
            el("div", { class: "dialog-proposal-title", text: proposal.title }),
            el("div", { class: "dialog-proposal-desc", text: proposal.description }),
            values,
            actions,
          ),
        );
      }
      body.push(
        el("div", { class: "dialog-resolve-heading", text: "Suggested fixes" }),
        proposalList,
      );
    }
    handle.setBody(body);

    const footer: HTMLElement[] = [];
    if (hasIssues && context) {
      footer.push(
        button(
          busy ? "Checking..." : "Try to resolve",
          () => loadProposals(),
          { variant: "primary", iconName: "wrench", disabled: busy },
        ),
      );
    }
    footer.push(button("Close", () => handle.close(), { variant: "ghost", iconName: "x" }));
    handle.setFooter(footer);
  }

  render();
}
