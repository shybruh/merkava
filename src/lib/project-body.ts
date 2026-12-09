// Turns a mod's long description (Markdown from Modrinth, HTML from CurseForge) into safe HTML.
// The text comes from the mod's author, so everything goes through DOMPurify: no scripts,
// no event handlers, no iframes or forms, and only http(s) links and images.
import DOMPurify from "dompurify";
import { marked } from "marked";

const ALLOWED_URL = /^https?:\/\//i;

let hooked = false;
function hook() {
  if (hooked) return;
  hooked = true;
  DOMPurify.addHook("afterSanitizeAttributes", (node) => {
    if (node instanceof HTMLAnchorElement) {
      const href = node.getAttribute("href") ?? "";
      if (!ALLOWED_URL.test(href)) node.removeAttribute("href");
      node.setAttribute("rel", "noreferrer noopener");
      node.setAttribute("target", "_blank");
    }
    if (node instanceof HTMLImageElement) {
      const src = node.getAttribute("src") ?? "";
      if (!ALLOWED_URL.test(src)) node.remove();
      else {
        node.setAttribute("loading", "lazy");
        node.setAttribute("referrerpolicy", "no-referrer");
      }
    }
  });
}

export function renderProjectBody(body: string, format: "markdown" | "html"): string {
  hook();
  // Modrinth descriptions mix Markdown with raw HTML (centred images, <details>…)
  const html = format === "markdown" ? (marked.parse(body, { async: false, gfm: true, breaks: false }) as string) : body;
  return DOMPurify.sanitize(html, {
    FORBID_TAGS: ["style", "iframe", "form", "input", "button", "textarea", "select", "object", "embed", "video", "audio", "svg", "math"],
    FORBID_ATTR: ["style", "class", "id", "width", "height"],
  });
}
