/** 设置 › 窗口与通知，以及"外观"里的云母效果。都是界面偏好（`ui.json`），由宿主执行（useDesktopSync）。 */
import { Dropdown, Option, Switch } from "@fluentui/react-components";
import { CONTROL_WIDTH, OptionGroup, OptionRow, fitListbox } from "../../components/OptionList";
import type { CloseAction, DesktopPrefs } from "../../core/types.gen";
import { useDesktop, useUi } from "../../store";
import { tr } from "../../i18n";

const CLOSE_LABEL: Record<CloseAction, string> = { ask: tr`每次询问`, tray: tr`最小化到托盘`, exit: tr`退出程序` };

function Toggle({ name, label, desc, disabled }: { name: Exclude<keyof DesktopPrefs, "close_action">; label: string; desc?: string; disabled?: boolean }) {
  const on = useUi((x) => x.desktop[name]);
  const set = useUi((x) => x.setDesktop);
  return <OptionRow label={label} desc={desc} anchor={label} control={<Switch disabled={disabled} checked={on} onChange={(_, d) => set({ [name]: d.checked })} />} />;
}

/** 只在支持的系统上显示（useMicaSupported） */
export function MicaItem() {
  return <Toggle name="mica" label={tr`云母效果`} desc={tr`让窗口背景透出桌面壁纸的颜色`} />;
}

export function DesktopSection({ className }: { className?: string }) {
  const closeAction = useUi((x) => x.desktop.close_action);
  const set = useUi((x) => x.setDesktop);
  const noTray = useDesktop((x) => x.status !== null && !x.status.tray);
  return (
    <OptionGroup id="set-desktop" title={tr`窗口与通知`} className={className}>
      <OptionRow
        label={tr`关闭窗口时`}
        desc={noTray ? tr`当前桌面环境没有系统托盘，关闭窗口会直接退出` : undefined}
        anchor={tr`关闭窗口时`}
        control={
          <Dropdown
            {...fitListbox}
            disabled={noTray}
            value={CLOSE_LABEL[noTray ? "exit" : closeAction]}
            selectedOptions={[closeAction]}
            onOptionSelect={(_, d) => d.optionValue && set({ close_action: d.optionValue as CloseAction })}
            style={{ minWidth: 0, width: CONTROL_WIDTH }}
          >
            {(Object.keys(CLOSE_LABEL) as CloseAction[]).map((a) => (
              <Option key={a} value={a}>
                {CLOSE_LABEL[a]}
              </Option>
            ))}
          </Dropdown>
        }
      />
      <Toggle name="silent_start" label={tr`启动时隐藏到托盘`} desc={tr`打开程序时不显示窗口，点托盘图标再打开`} disabled={noTray} />
      <Toggle name="remember_window" label={tr`记住窗口的位置和大小`} />
      <Toggle name="always_on_top" label={tr`窗口置顶`} />
      <Toggle name="notify" label={tr`下载结束时发送系统通知`} desc={tr`任务全部完成或有任务失败时通知，窗口在前台时不发`} />
    </OptionGroup>
  );
}
