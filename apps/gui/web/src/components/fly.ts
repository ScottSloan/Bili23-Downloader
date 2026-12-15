/**
 * "飞入下载"动效（借鉴竞品 A）：建任务时，几张小封面从下载按钮飞向导航栏的"下载"入口，
 * 告诉用户任务去了哪里。减少动态效果时不调用。用原生 Web Animations API，不依赖 React 渲染。
 */
import { coverUrl } from "../core/cover";

/** covers：B 站图床上的封面地址；没有封面时飞一个占位块 */
export function flyToDownloads(from: HTMLElement, covers: (string | undefined)[]) {
  const target = document.querySelector<HTMLElement>('[data-nav="downloads"]');
  if (!target) return;
  const a = from.getBoundingClientRect();
  const b = target.getBoundingClientRect();
  covers.forEach((cover, i) => {
    const el = document.createElement("div");
    Object.assign(el.style, {
      position: "fixed",
      left: `${a.left + a.width / 2 - 24}px`,
      top: `${a.top + a.height / 2 - 14}px`,
      width: "48px",
      height: "27px",
      borderRadius: "6px",
      // 占位色是半透明的，飞行途中要垫一层实底
      background: cover
        ? `center / cover no-repeat url("${coverUrl(cover, "small")}"), var(--b23-card)`
        : "linear-gradient(var(--b23-ph-bg), var(--b23-ph-bg)), var(--b23-card)",
      border: "1.5px solid var(--b23-ph-fg)",
      boxShadow: "0 4px 12px rgba(0,0,0,.25)",
      zIndex: "9999",
      pointerEvents: "none",
    } satisfies Partial<CSSStyleDeclaration>);
    document.body.appendChild(el);
    const dx = b.left + b.width / 2 - (a.left + a.width / 2);
    const dy = b.top + b.height / 2 - (a.top + a.height / 2);
    const anim = el.animate(
      [
        { transform: "translate(0,0) scale(1)", opacity: 1 },
        { transform: `translate(${dx * 0.55}px, ${dy * 0.35 - 60}px) scale(.8)`, opacity: 1, offset: 0.5 },
        { transform: `translate(${dx}px, ${dy}px) scale(.25)`, opacity: 0.2 },
      ],
      { duration: 560, delay: i * 50, easing: "cubic-bezier(.33,0,.67,1)", fill: "forwards" },
    );
    anim.onfinish = () => el.remove();
    // 兜底：窗口在后台时动画可能不执行，到时间一律移除
    setTimeout(() => el.remove(), 1200 + i * 50);
  });
}
