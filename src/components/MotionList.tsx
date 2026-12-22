import { Component, createRef, type ReactNode, type RefObject } from "react";
import { reducedMotion } from "@/lib/motion";

interface MotionListProps {
  /** What's in the list, in the order of `children` */
  ids: string[];
  as?: "ul" | "div";
  className?: string;
  children: ReactNode;
}

type Spots = Map<string, { el: HTMLElement; x: number; y: number }>;

/**
 * A list or grid whose items slide to their new place when one is removed or the order changes, while
 * the removed one fades out. A class, because only `getSnapshotBeforeUpdate` can see where things
 * were right before React changes them. It measures nothing unless the items changed.
 */
export class MotionList extends Component<MotionListProps> {
  private box = createRef<HTMLElement>();

  private spots(ids: string[]): Spots {
    const items = [...(this.box.current?.children ?? [])].filter((c) => !(c as HTMLElement).dataset.leaving) as HTMLElement[];
    return new Map(ids.flatMap((id, i) => (items[i] ? [[id, { el: items[i], x: items[i].offsetLeft, y: items[i].offsetTop }]] : [])));
  }

  getSnapshotBeforeUpdate(prev: MotionListProps): Spots | null {
    return prev.ids.join("\n") === this.props.ids.join("\n") || reducedMotion() ? null : this.spots(prev.ids);
  }

  componentDidUpdate(_prev: MotionListProps, _state: unknown, before: Spots | null) {
    const box = this.box.current;
    if (!before || !box) return;
    const onScreen = (el: HTMLElement, dy = 0) => {
      const r = el.getBoundingClientRect();
      return r.bottom + dy > 0 && r.top + dy < window.innerHeight;
    };
    const now = this.spots(this.props.ids);
    const moves = [...now].flatMap(([id, to]) => {
      const from = before.get(id);
      const [dx, dy] = from ? [from.x - to.x, from.y - to.y] : [0, 0];
      return (dx || dy) && (onScreen(to.el) || onScreen(to.el, dy)) ? [{ el: to.el, dx, dy }] : [];
    });
    for (const { el, dx, dy } of moves)
      el.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: "none" }], {
        duration: 240,
        easing: "cubic-bezier(0.2, 0.8, 0.2, 1)",
      });

    // One item taken out: a copy of it fades where it was. More at once is a filter; those just go.
    const gone = [...before].filter(([id]) => !now.has(id));
    if (gone.length !== 1) return;
    const { el, x, y } = gone[0][1];
    // Already out of the page, so its size comes from the copy's own layout
    const ghost = el.cloneNode(true) as HTMLElement;
    ghost.dataset.leaving = "true";
    ghost.inert = true;
    ghost.classList.remove("motion-card-in");
    const sample = now.values().next().value?.el;
    Object.assign(ghost.style, {
      position: "absolute",
      left: `${x}px`,
      top: `${y}px`,
      width: sample ? `${sample.offsetWidth}px` : "auto",
      margin: "0",
      pointerEvents: "none",
    });
    box.append(ghost);
    const fade = ghost.animate([{}, { opacity: 0, transform: "scale(0.94)" }], { duration: 140, easing: "ease-in", fill: "forwards" });
    fade.onfinish = fade.oncancel = () => ghost.remove();
  }

  render() {
    const { as: Tag = "div", className, children } = this.props;
    return (
      <Tag ref={this.box as RefObject<HTMLDivElement & HTMLUListElement>} className={`relative ${className ?? ""}`}>
        {children}
      </Tag>
    );
  }
}
