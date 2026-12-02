/**
 * 鼠标框选（在滚动容器里拖出矩形，选中与之相交的条目）。
 *
 * - 与 Windows 资源管理器一致：直接按住左键拖动就是框选（从空白处或条目上都可以）；列表内不做文本选择；
 * - 条目用 data-sel-id 标记；按下后移动超过 5px 才算框选，否则仍是普通点击；
 * - 直接框选替换当前选择；按住 Ctrl（macOS 为 ⌘）或 Shift 框选是"追加"；
 * - 拖到容器上下边缘会自动滚动；虚拟列表滚出视口的条目会被卸载，所以每个条目第一次出现时记下它在内容坐标中的位置，
 *   之后即使被卸载，也按记下的位置判断是否在框内；
 * - 从按钮、复选框、输入框上按下不会开始框选。
 */
import { useEffect, useRef, useState } from "react";

export interface MarqueeBox {
  left: number;
  top: number;
  width: number;
  height: number;
}

export type MarqueePhase = "start" | "move" | "end";

const EDGE = 40;
const THRESHOLD = 5;

export function useMarquee(
  el: HTMLElement | null,
  onChange: (hits: Set<string>, additive: boolean, phase: MarqueePhase) => void,
): MarqueeBox | null {
  const [box, setBox] = useState<MarqueeBox | null>(null);
  const cb = useRef(onChange);
  cb.current = onChange;

  useEffect(() => {
    if (!el) return;
    let st: {
      x0: number;
      y0: number;
      cx: number;
      cy: number;
      active: boolean;
      additive: boolean;
      cache: Map<string, DOMRect>;
      raf: number;
    } | null = null;

    const toContent = (cx: number, cy: number) => {
      const r = el.getBoundingClientRect();
      return { x: cx - r.left + el.scrollLeft, y: cy - r.top + el.scrollTop };
    };

    const update = () => {
      if (!st?.active) return;
      const r = el.getBoundingClientRect();
      // 记录当前渲染出来的条目在内容坐标中的位置
      el.querySelectorAll<HTMLElement>("[data-sel-id]").forEach((n) => {
        const b = n.getBoundingClientRect();
        st!.cache.set(n.dataset.selId!, new DOMRect(b.left - r.left + el.scrollLeft, b.top - r.top + el.scrollTop, b.width, b.height));
      });
      const p = toContent(st.cx, st.cy);
      const x1 = Math.min(st.x0, p.x);
      const y1 = Math.min(st.y0, p.y);
      const x2 = Math.max(st.x0, p.x);
      const y2 = Math.max(st.y0, p.y);
      const hits = new Set<string>();
      st.cache.forEach((b, id) => {
        if (b.right > x1 && b.left < x2 && b.bottom > y1 && b.top < y2) hits.add(id);
      });
      cb.current(hits, st.additive, "move");
      setBox({ left: x1 - el.scrollLeft, top: y1 - el.scrollTop, width: x2 - x1, height: y2 - y1 });
    };

    const tick = () => {
      if (!st?.active) return;
      const r = el.getBoundingClientRect();
      let dy = 0;
      if (st.cy < r.top + EDGE) dy = -Math.ceil((r.top + EDGE - st.cy) / 3);
      else if (st.cy > r.bottom - EDGE) dy = Math.ceil((st.cy - (r.bottom - EDGE)) / 3);
      if (dy) {
        el.scrollTop += dy;
        update();
      }
      st.raf = requestAnimationFrame(tick);
    };

    const onMove = (e: PointerEvent) => {
      if (!st) return;
      st.cx = e.clientX;
      st.cy = e.clientY;
      if (!st.active) {
        const p = toContent(e.clientX, e.clientY);
        if (Math.hypot(p.x - st.x0, p.y - st.y0) < THRESHOLD) return;
        st.active = true;
        document.body.style.userSelect = "none";
        cb.current(new Set(), st.additive, "start");
        st.raf = requestAnimationFrame(tick);
      }
      update();
    };

    const onUp = () => {
      removeEventListener("pointermove", onMove);
      removeEventListener("pointerup", onUp);
      if (st?.active) {
        cancelAnimationFrame(st.raf);
        document.body.style.userSelect = "";
        cb.current(new Set(), st.additive, "end");
        // 拖动结束后紧跟的那次 click 不算点击（否则会把框选结果替换成单选）
        const stop = (ev: MouseEvent) => {
          ev.stopPropagation();
          ev.preventDefault();
        };
        addEventListener("click", stop, { capture: true, once: true });
        setTimeout(() => removeEventListener("click", stop, { capture: true }), 0);
      }
      st = null;
      setBox(null);
    };

    const onDown = (e: PointerEvent) => {
      if (e.button !== 0) return;
      const t = e.target as HTMLElement;
      if (t.closest("button, input, a, [role=button], [data-no-marquee]")) return;
      // 点在滚动条上
      if (e.clientX - el.getBoundingClientRect().left > el.clientWidth) return;
      const p = toContent(e.clientX, e.clientY);
      st = { x0: p.x, y0: p.y, cx: e.clientX, cy: e.clientY, active: false, additive: e.shiftKey || e.ctrlKey || e.metaKey, cache: new Map(), raf: 0 };
      addEventListener("pointermove", onMove);
      addEventListener("pointerup", onUp);
    };

    const onScroll = () => update();
    el.addEventListener("pointerdown", onDown);
    el.addEventListener("scroll", onScroll);
    return () => {
      el.removeEventListener("pointerdown", onDown);
      el.removeEventListener("scroll", onScroll);
      removeEventListener("pointermove", onMove);
      removeEventListener("pointerup", onUp);
      if (st) cancelAnimationFrame(st.raf);
      document.body.style.userSelect = "";
    };
  }, [el]);

  return box;
}
