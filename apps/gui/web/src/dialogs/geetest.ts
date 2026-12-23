/**
 * 极验（geetest v3）在 WebView 中完成（ADR-006：challenge 由 core 获取，前端只渲染验证码并把结果回传）。
 *
 * 【未实测】需要真实账号走一次短信登录确认（P5-03）：脚本地址与 CSP 放行的域名按极验 v3 的公开接入方式填写。
 */
import type { Captcha, GeetestResult } from "../core/types.gen";
import { tr } from "../i18n";

const SCRIPT = "https://static.geetest.com/static/tools/gt.js";

interface CaptchaObject {
  onReady(cb: () => void): CaptchaObject;
  onSuccess(cb: () => void): CaptchaObject;
  onError(cb: (e: unknown) => void): CaptchaObject;
  onClose(cb: () => void): CaptchaObject;
  verify(): void;
  getValidate(): { geetest_challenge: string; geetest_validate: string; geetest_seccode: string } | false;
  destroy?: () => void;
}

type InitGeetest = (
  config: { gt: string; challenge: string; offline: boolean; new_captcha: boolean; product: "bind"; lang: string; https: boolean },
  callback: (obj: CaptchaObject) => void,
) => void;

declare global {
  interface Window {
    initGeetest?: InitGeetest;
  }
}

let loading: Promise<InitGeetest> | null = null;

function loadScript(): Promise<InitGeetest> {
  if (window.initGeetest) return Promise.resolve(window.initGeetest);
  loading ??= new Promise<InitGeetest>((resolve, reject) => {
    const el = document.createElement("script");
    el.src = SCRIPT;
    el.async = true;
    el.onload = () => (window.initGeetest ? resolve(window.initGeetest) : reject(new Error(tr`极验脚本没有提供 initGeetest`)));
    el.onerror = () => {
      loading = null;
      reject(new Error(tr`人机验证加载失败，请检查网络`));
    };
    document.head.appendChild(el);
  });
  return loading;
}

/** 弹出极验并等待用户完成；用户关闭验证窗口时以“已取消”拒绝。 */
export async function runGeetest(captcha: Captcha): Promise<GeetestResult> {
  const init = await loadScript();
  return new Promise<GeetestResult>((resolve, reject) => {
    init(
      { gt: captcha.gt, challenge: captcha.challenge, offline: false, new_captcha: true, product: "bind", lang: "zh-cn", https: true },
      (obj) => {
        obj
          .onReady(() => obj.verify())
          .onSuccess(() => {
            const v = obj.getValidate();
            obj.destroy?.();
            if (!v) return reject(new Error(tr`人机验证没有完成`));
            resolve({ validate: v.geetest_validate, seccode: v.geetest_seccode });
          })
          .onError((e) => {
            obj.destroy?.();
            reject(new Error(tr`人机验证出错：${String((e as { msg?: string })?.msg ?? e)}`));
          })
          .onClose(() => reject(new Error(tr`已取消人机验证`)));
      },
    );
  });
}
