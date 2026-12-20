/* The board: columns, cards, drag and drop, and the card modal. */

import { state } from "../state.js";
import { ic } from "../components/icons.js";
import { escapeHtml } from "../dom.js";

export const LABELS = [
  ["#4cc38a", "Ready"],
  ["#f2b24c", "Needs review"],
  ["#f0706b", "Blocked"],
  ["#7f77dd", "Idea"],
  ["#5ad1c8", "Agent"],
];

/* Preview cards only. Class is intentionally not `.bc` so smoke and drag
   handlers never treat them as real board cards. */
const SAMPLE_CARDS = {
  0: [
    { t: "Clarify agent permission copy", lb: [3], due: "Apr 18", ck: "0/3" },
    { t: "Draft weekly status prompt", lb: [4], due: "", ck: "" },
  ],
  1: [
    { t: "Polish Automations empty state", lb: [4, 0], due: "Today", ck: "2/4" },
  ],
  2: [
    { t: "Verify dashboard chart ranges", lb: [1], due: "Apr 16", ck: "3/3" },
  ],
  3: [
    { t: "Ship black & white shell theme", lb: [0], due: "", ck: "" },
  ],
};

export function findCard(id) {
  for (const column of state.board) {
    for (const card of column.cards) {
      if (card.id === id) return [column, card];
    }
  }
  return [];
}

/* A card that waits on another card in a later column is blocked by it. */
function blockedBy(card) {
  if (!card.dep) return null;
  const [column, dependency] = findCard(card.dep);
  return dependency && column !== state.board[state.board.length - 1] ? dependency : null;
}

function labels(indexes) {
  return `<div class="row" style="flex-wrap:wrap;gap:4px">${indexes
    .map((index) => `<span class="lbp"><span class="dot" style="background:${LABELS[index][0]};width:7px;height:7px"></span>${LABELS[index][1]}</span>`)
    .join("")}</div>`;
}

function cardFace(card) {
  const blocker = blockedBy(card);
  const checklist = card.ck.length ? `${card.ck.filter((item) => item.done).length}/${card.ck.length}` : "";
  return `<div class="bc" draggable="true" data-card="${card.id}" data-a="cardo" data-v="${card.id}">${labels(card.lb)}
<div class="bc-title">${escapeHtml(card.t)}</div>
<div class="mu sm row bc-meta">${card.due ? `<span>${ic("calendar")} ${escapeHtml(card.due)}</span>` : ""}${checklist ? `<span>${ic("ck")} ${checklist}</span>` : ""}${card.cmc ? `<span>${card.cmc} comments</span>` : ""}${blocker ? `<span class="er">Blocked by: ${escapeHtml(blocker.t)}</span>` : ""}</div></div>`;
}

function sampleFace(card) {
  return `<div class="bc-demo" aria-hidden="true">${labels(card.lb)}
<div class="bc-title">${escapeHtml(card.t)}</div>
<div class="mu sm row bc-meta">${card.due ? `<span>${escapeHtml(card.due)}</span>` : ""}${card.ck ? `<span>${escapeHtml(card.ck)}</span>` : ""}</div></div>`;
}

export function boardView() {
  const query = state.bq.toLowerCase();
  const total = state.board.reduce((sum, column) => sum + column.cards.length, 0);
  const showSamples = total === 0 && !query;

  const columns = state.board
    .map((column, index) => {
      const cards = column.cards.filter((card) => card.t.toLowerCase().includes(query));
      const body = cards.length
        ? cards.map(cardFace).join("")
        : showSamples
          ? (SAMPLE_CARDS[index] || []).map(sampleFace).join("")
          : '<div class="bl-empty mu sm">No cards in this list</div>';
      return `<div class="bl" data-list="${column.id}" data-tone="${index}">
<div class="bl-head"><div class="bl-title"><span class="bl-dot"></span><b>${escapeHtml(column.n)}</b></div>
<span class="bl-count">${cards.length}</span>
<button class="ib" data-a="lren" data-v="${column.id}" aria-label="List menu">${ic("dt")}</button></div>
<div class="bl-cards">${body}</div>
<div class="bl-add row"><input class="in" id="nc${column.id}" placeholder="Add a card" aria-label="Add a card to ${escapeHtml(column.n)}"><button class="ol" data-a="cadd" data-v="${column.id}">Add</button></div>
</div>`;
    })
    .join("");

  const banner = showSamples
    ? `<div class="page-sample-banner board-banner"><span class="chip sm">Sample preview</span><span class="mu sm">Example cards only — add a real card to replace them.</span></div>`
    : "";

  return `<div class="hd"><div class="hd-stack"><b>Board</b><span class="mu sm">XELOXY app · ${total} card${total === 1 ? "" : "s"}</span></div><span class="sp"></span><input class="in board-filter" data-a="bq" placeholder="Filter cards" value="${escapeHtml(state.bq)}" aria-label="Filter cards"><button class="ol" data-a="lst">${ic("pl")} Add list</button></div>
${banner}<div class="bd">${columns}</div>`;
}

/* One line of the card's history. The backend names the action, so the
   line says what happened instead of guessing it from the columns. */
function historyLine(event) {
  const action = event.action || "changed";
  if (action === "moved") {
    const from = event.from_column ? ` from ${event.from_column}` : "";
    const to = event.to_column ? ` to ${event.to_column}` : "";
    return `Moved${from}${to}`;
  }
  if (action === "commented") return `Comment: ${event.detail || ""}`;
  if (action === "dependencies") return "Dependencies changed";
  if (action === "created") return "Created";
  return action.charAt(0).toUpperCase() + action.slice(1);
}

/* When it happened, in the reader's own words. */
function historyTime(milliseconds) {
  const date = new Date(Number(milliseconds));
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleString([], { dateStyle: "medium", timeStyle: "short" });
}

export function cardModal() {
  const [column, card] = findCard(state.cardSel);
  if (!card) return "";
  const others = state.board.flatMap((item) => item.cards).filter((item) => item.id !== card.id);

  return `<div class="md" style="width:min(560px,94vw)"><div class="row"><span class="mu sm">in ${escapeHtml(column.n)}</span><span class="sp"></span><button data-a="mx" aria-label="Close">×</button></div><input class="in" data-f="t" value="${escapeHtml(card.t)}" style="font-size:16px;font-weight:600;margin:8px 0"><div class="mu sm">Labels</div><div class="row" style="flex-wrap:wrap;margin:6px 0">${LABELS.map(
    (label, index) =>
      `<button class="chip" data-a="clb" data-v="${index}" style="${card.lb.includes(index) ? "background:var(--hv)" : ""}"><span class="dot" style="background:${label[0]}"></span>${label[1]}${card.lb.includes(index) ? " ✓" : ""}</button>`,
  ).join("")}</div><div class="mu sm">Description</div><textarea class="in" data-f="d" style="min-height:70px" placeholder="Add a description">${escapeHtml(card.d)}</textarea><div class="g2" style="margin-top:10px"><div><div class="mu sm">Due date</div><input class="in" type="date" data-f="due" value="${escapeHtml(card.due)}"></div><div><div class="mu sm">Blocked by</div><select class="in" data-f="dep"><option value="0">Nothing</option>${others.map(
    (other) => `<option value="${other.id}" ${card.dep === other.id ? "selected" : ""}>${escapeHtml(other.t)}</option>`,
  ).join("")}</select></div></div><div class="mu sm" style="margin-top:12px">Checklist</div>${card.ck
    .map(
      (item, index) =>
        `<div class="row"><button class="ib" data-a="ckt" data-v="${index}">${item.done ? "☑" : "☐"}</button><span style="${item.done ? "text-decoration:line-through;color:var(--mu)" : ""}">${escapeHtml(item.t)}</span></div>`,
    )
    .join("")}<div class="row"><input class="in" id="cki" placeholder="Add an item"><button class="ol" data-a="cka">Add</button></div><div class="mu sm" style="margin-top:12px">Comments</div>${card.cm
    .map((comment) => `<div class="cd pad sm row" style="margin:6px 0"><span style="flex:1">${escapeHtml(comment.body ?? comment)}</span>${comment.id ? `<button class="ol" data-a="cmr" data-v="${escapeHtml(comment.id)}" aria-label="Remove comment">×</button>` : ""}</div>`)
    .join("")}<div class="row"><input class="in" id="cmi" placeholder="Write a comment"><button class="ol" data-a="cma">Add</button></div><div class="mu sm" style="margin-top:12px">History</div>${
      state.cardHistory.length
        ? state.cardHistory
            .map(
              (event) =>
                `<div class="cd pad sm row" style="margin:6px 0"><span style="flex:1">${escapeHtml(historyLine(event))}</span><span class="mu sm">${escapeHtml(historyTime(event.at))}</span></div>`,
            )
            .join("")
        : '<div class="mu sm">Nothing has happened to this card yet.</div>'
    }<div class="row" style="margin-top:16px"><button class="ol" data-a="crun">Run with agent</button><button class="ol er" data-a="cdel">Delete card</button><span class="sp"></span><button class="pb" data-a="mx">Done</button></div></div>`;
}
