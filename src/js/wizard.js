// The pieces of the guided "New server" setup, shared with the developer page.
import { html, icon } from "./core.js";

/** Progress along the top. A step already reached can be pressed to go back to it. */
export const stepRail = (labels, values, current, reached) => html`<ol class="wzr" aria-label="Progress">${labels.map((label, i) => {
  const done = i !== current && i < reached;
  return html`<li class="${i === current ? "on" : done ? "done" : ""}">
    <button type="button" data-act="wzStep" data-step-to="${i}" ${i === current ? html`aria-current="step"` : ""} ${i > reached ? "disabled" : ""}>
      <span class="wzr-n">${done ? icon("check") : i + 1}</span><b>${label}</b><small>${i <= reached ? values[i] || "" : ""}</small>
    </button></li>`;
})}</ol>`;

/** What is about to be made. Each row goes back to the step that set it. */
export const reviewSummary = ({ icon: name, picture, title, detail, rows }) => html`
  <div class="rv-head">${picture ? html`<img src="${picture}" alt="">` : html`<canvas data-icon="${name}"></canvas>`}<div><b>${title}</b><small>${detail}</small></div></div>
  <dl class="rv">${rows.map(([step, label, value]) => html`<div class="rv-row"><dt>${label}</dt><dd>${value}</dd><button type="button" class="btn sm" data-act="wzStep" data-step-to="${step}" aria-label="Change ${label.toLowerCase()}">Change</button></div>`)}</dl>`;
