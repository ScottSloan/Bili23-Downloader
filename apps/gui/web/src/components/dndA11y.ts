/**
 * dnd-kit 的读屏说明与播报（默认是英文），统一改为中文。
 * 用法：<DndContext accessibility={zhDndA11y("这个标签页", (id) => `“${title(id)}”标签页`)} …>
 *
 * - thing：操作说明里怎么称呼被拖动的东西，带量词（这个标签页、这个片段、这一层目录、这一列）；
 * - nameOf：把条目 id 变成读出来的名字（建议带上名词，例如“星海旅人”标签页、第 2 层目录）；
 * - instructions：不支持键盘拖动时（例如标签栏）改用自己的说明。
 */
import type { Announcements, ScreenReaderInstructions, UniqueIdentifier } from "@dnd-kit/core";
import { tr } from "../i18n";

export function zhDndA11y(thing: string, nameOf: (id: UniqueIdentifier) => string, instructions?: string): { announcements: Announcements; screenReaderInstructions: ScreenReaderInstructions } {
  const name = (id: UniqueIdentifier) => {
    try {
      return nameOf(id) || String(id);
    } catch {
      return String(id);
    }
  };
  return {
    screenReaderInstructions: {
      draggable: instructions ?? tr`按空格键拿起${thing}，用方向键移动，再按空格键放下；按 Esc 取消。`,
    },
    announcements: {
      onDragStart: ({ active }) => tr`拿起了${name(active.id)}`,
      onDragOver: ({ active, over }) => (over ? tr`${name(active.id)}移到了${name(over.id)}的位置` : tr`${name(active.id)}不在可以放下的位置`),
      onDragEnd: ({ active, over }) => (over ? tr`${name(active.id)}放在了${name(over.id)}的位置` : tr`放下了${name(active.id)}`),
      onDragCancel: ({ active }) => tr`取消了移动${name(active.id)}，已放回原处`,
    },
  };
}
