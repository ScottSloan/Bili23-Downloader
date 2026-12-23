/**
 * 登录账号自己的列表：收藏夹与订阅（`account.folders`）、追番追剧（`account.follows`）。
 * 起始页与全局搜索共用一份，用到时才取；换账号、退出登录时清空。
 */
import { create } from "zustand";
import { account } from "../core/api";
import { errorText } from "../core/errors";
import type { FolderEntry, FollowEntry, FollowKind } from "../core/types.gen";
import { useApp } from "./app";

interface Follows {
  entries: FollowEntry[];
  page: number;
  total: number;
  hasMore: boolean;
  loading: boolean;
  error?: string;
}

interface AccountState {
  /** null = 还没有取过 */
  folders: FolderEntry[] | null;
  foldersLoading: boolean;
  foldersError?: string;
  follows: Partial<Record<FollowKind, Follows>>;
  loadFolders: (force?: boolean) => Promise<void>;
  /** 取第一页（已经取过时不再取，除非 force） */
  loadFollows: (kind: FollowKind, force?: boolean) => Promise<void>;
  loadMoreFollows: (kind: FollowKind) => Promise<void>;
}

const EMPTY: Follows = { entries: [], page: 0, total: 0, hasMore: false, loading: false };
/** 每次清空加一：清空之前发出的请求返回后不再写入（可能是上一个账号的） */
let epoch = 0;
let foldersRequest: Promise<void> | null = null;

export const useAccount = create<AccountState>((set, get) => {
  const fetchFollows = async (kind: FollowKind, page: number) => {
    const at = epoch;
    const patch = (p: Partial<Follows>) => at === epoch && set((s) => ({ follows: { ...s.follows, [kind]: { ...EMPTY, ...s.follows[kind], ...p } } }));
    patch({ loading: true, error: undefined });
    try {
      const r = await account.follows(kind, page);
      const before = page > 1 ? (get().follows[kind]?.entries ?? []) : [];
      patch({ entries: [...before, ...r.entries], page: r.page, total: r.total, hasMore: r.has_more, loading: false });
    } catch (e) {
      patch({ loading: false, error: errorText(e) });
    }
  };
  return {
    folders: null,
    foldersLoading: false,
    follows: {},
    loadFolders: (force) => {
      if (foldersRequest) return foldersRequest;
      if (get().folders && !force) return Promise.resolve();
      const at = epoch;
      set({ foldersLoading: true, foldersError: undefined });
      const request = account
        .folders()
        .then((folders) => void (at === epoch && set({ folders, foldersLoading: false })))
        .catch((e: unknown) => void (at === epoch && set({ foldersError: errorText(e), foldersLoading: false })))
        .finally(() => {
          if (foldersRequest === request) foldersRequest = null;
        });
      foldersRequest = request;
      return request;
    },
    loadFollows: async (kind, force) => {
      const now = get().follows[kind];
      if (now?.loading || (now?.page && !force)) return;
      await fetchFollows(kind, 1);
    },
    loadMoreFollows: async (kind) => {
      const now = get().follows[kind];
      if (!now || now.loading || !now.hasMore) return;
      await fetchFollows(kind, now.page + 1);
    },
  };
});

useApp.subscribe((s, before) => {
  if (s.auth?.logged_in === before.auth?.logged_in && s.auth?.uid === before.auth?.uid) return;
  epoch++;
  foldersRequest = null;
  useAccount.setState({ folders: null, foldersLoading: false, foldersError: undefined, follows: {} });
});
