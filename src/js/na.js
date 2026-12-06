// Greys out a reading that this server can never provide and says why on hover.

export function unavailable(node, title, reason) {
  const was = node.classList.contains("na");
  node.classList.toggle("na", !!reason);
  if (reason) {
    node.setAttribute("aria-disabled", "true");
    node.tabIndex = 0;
    node.dataset.tip = title;
    node.dataset.sub = reason;
  } else if (was) {
    node.removeAttribute("aria-disabled");
    node.removeAttribute("tabindex");
    delete node.dataset.tip;
    delete node.dataset.sub;
  }
  return !!reason;
}
