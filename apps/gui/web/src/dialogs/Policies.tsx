/**
 * 使用条款与隐私政策。条款沿用 2.x（`Translator.TERMS_OF_USE`），第一次启动时要同意才能继续；
 * 隐私政策按 3.x 实际发出的数据改写（检查更新见 `crates/api/src/update.rs`）。设置 › 关于里随时能看。
 */
import { useState } from "react";
import { Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, Link, Text } from "@fluentui/react-components";
import { useNotify } from "../components/notify";
import { desktop } from "../core/api";
import { useUi } from "../store";
import { useSurfaceMotion } from "../theme/context";
import { tr } from "../i18n";

/** 条款有实质改动时加一，已经同意过的用户会再看到一次 */
export const TERMS_VERSION = 1;

type Policy = "terms" | "privacy";

/** `**…**` 之间的文字加粗 */
const POLICIES: Record<Policy, { title: string; text: string[] }> = {
  terms: {
    title: tr`使用条款`,
    text: [
      tr`本软件仅供个人学习与研究用途，任何通过本项目下载的内容**仅限于个人非商业使用，严禁用于任何形式的商业目的、公开传播、分发、转售或非法牟利。**`,
      tr`本软件仅基于用户自身账号的合法访问权限进行操作，**不会绕过任何付费墙、会员限制或技术保护措施。**您所下载的内容，必须是您通过正常登录账号后可在目标平台上公开访问或拥有使用权的部分。若您的账号无权访问某内容，则本软件无法也不应被用于获取该内容。`,
      tr`**请勿将本软件用于批量抓取、未经授权的内容分发或任何违反目标平台服务条款的行为。**若您的使用行为导致账号封禁、版权纠纷或其他法律问题，开发者概不负责。`,
      tr`在任何情况下，开发者均不对因使用或无法使用本软件所导致的任何直接、间接、附带或后果性损害承担责任。您理解并同意，使用本软件即代表您已充分了解上述风险，并自愿承担全部后果。`,
      tr`**继续使用本软件即表示您已阅读、理解并同意遵守上述所有条款。**`,
    ],
  },
  privacy: {
    title: tr`隐私政策`,
    text: [
      tr`本软件是一款本地桌面应用程序。**它不会收集、分析您的浏览行为、下载历史等任何使用数据，也不会将其上传给开发者或任何第三方。**`,
      tr`通过您自己的哔哩哔哩账号获取的登录凭证（Cookie）**仅保存在您本地设备上**，且仅用于访问您有权访问的内容。下载任务、程序设置与日志同样只保存在您设备本地的文件中，不会被传输至其他任何地方。`,
      tr`在解析或下载内容时，本软件会使用您本地的登录凭证直接与哔哩哔哩自身的服务器通信，该部分流量适用哔哩哔哩自身的隐私政策，不在本政策约束范围内。`,
      tr`检查更新时，本软件会把当前版本号、是否接收预发布版本和界面语言发送给更新服务（verhub.hanloth.cn），**其中不包含登录信息，也不包含任何可用于识别您个人身份的信息。**`,
      tr`本软件不含任何形式的广告、追踪器或数据统计 SDK。若本政策在后续版本中发生变化，更新后的内容将在此处展示。`,
    ],
  },
};

function PolicyText({ policy }: { policy: Policy }) {
  return (
    <div style={{ display: "grid", gap: 12 }}>
      {POLICIES[policy].text.map((p) => (
        <Text key={p} block>
          {p.split("**").map((part, i) => (i % 2 ? <strong key={part}>{part}</strong> : part))}
        </Text>
      ))}
    </div>
  );
}

/** 设置 › 关于：打开后只读 */
export function PolicyLinks() {
  const [open, setOpen] = useState<Policy | null>(null);
  // 关闭动画期间仍显示原来的内容
  const [shown, setShown] = useState<Policy>("terms");
  const surfaceMotion = useSurfaceMotion();
  const show = (p: Policy) => {
    setShown(p);
    setOpen(p);
  };
  return (
    <>
      <Button onClick={() => show("terms")}>{POLICIES.terms.title}</Button>
      <Button onClick={() => show("privacy")}>{POLICIES.privacy.title}</Button>
      <Dialog open={!!open} onOpenChange={(_, d) => !d.open && setOpen(null)} {...surfaceMotion}>
        <DialogSurface>
          <DialogBody>
            <DialogTitle>{POLICIES[shown].title}</DialogTitle>
            <DialogContent>
              <PolicyText policy={shown} />
            </DialogContent>
            <DialogActions>
              <Button appearance="primary" onClick={() => setOpen(null)}>{tr`关闭`}</Button>
            </DialogActions>
          </DialogBody>
        </DialogSurface>
      </Dialog>
    </>
  );
}

/** 第一次启动时的条款；不同意就退出程序 */
export function TermsDialog({ hydrated }: { hydrated: boolean }) {
  const accepted = useUi((s) => s.acceptedTerms);
  const [policy, setPolicy] = useState<Policy>("terms");
  const surfaceMotion = useSurfaceMotion();
  const notify = useNotify();
  const other: Policy = policy === "terms" ? "privacy" : "terms";
  return (
    <Dialog open={hydrated && accepted < TERMS_VERSION} modalType="alert" {...surfaceMotion}>
      <DialogSurface>
        <DialogBody>
          <DialogTitle>{POLICIES[policy].title}</DialogTitle>
          <DialogContent>
            <PolicyText policy={policy} />
            <Link as="button" style={{ marginTop: 12 }} onClick={() => setPolicy(other)}>
              {policy === "terms" ? tr`查看隐私政策` : tr`返回使用条款`}
            </Link>
          </DialogContent>
          <DialogActions fluid>
            <Button onClick={() => void desktop.close("exit").catch((e: unknown) => notify.error(e, tr`窗口没有关闭`))}>{tr`不同意并退出`}</Button>
            <Button appearance="primary" onClick={() => useUi.getState().setAcceptedTerms(TERMS_VERSION)}>
              {tr`同意并继续`}
            </Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
