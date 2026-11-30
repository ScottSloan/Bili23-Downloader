//! `library.db` 的 schema（草案 03 §2）。迁移脚本只能追加。

use bili23_store::sqlite::DbSpec;

/// 库名（也是文件名）。
pub const DB_NAME: &str = "library.db";

const V1: &str = r"
CREATE TABLE roots (
    root_id           INTEGER PRIMARY KEY,
    path              TEXT    NOT NULL UNIQUE,
    volume_id         TEXT,
    volume_mount      TEXT,
    label             TEXT,
    reachable         INTEGER,
    last_reachable_at INTEGER,
    path_history      TEXT    NOT NULL DEFAULT '[]'
);

CREATE TABLE groups (
    group_id  INTEGER PRIMARY KEY,
    group_key TEXT    NOT NULL UNIQUE,
    title     TEXT    NOT NULL DEFAULT ''
);

CREATE TABLE items (
    rid            INTEGER PRIMARY KEY,
    item_id        TEXT    NOT NULL UNIQUE,
    source_key     TEXT    NOT NULL UNIQUE,
    content_kind   TEXT    NOT NULL,
    title          TEXT    NOT NULL COLLATE NOCASE,
    first_added_at INTEGER NOT NULL,
    meta_ref       TEXT
);

CREATE TABLE item_groups (
    item_id  TEXT    NOT NULL REFERENCES items (item_id) ON DELETE CASCADE,
    group_id INTEGER NOT NULL REFERENCES groups (group_id) ON DELETE CASCADE,
    PRIMARY KEY (item_id, group_id)
) WITHOUT ROWID;
CREATE INDEX idx_item_groups_group ON item_groups (group_id);

CREATE TABLE variants (
    variant_id    INTEGER PRIMARY KEY,
    item_id       TEXT    NOT NULL REFERENCES items (item_id) ON DELETE CASCADE,
    profile       TEXT    NOT NULL,
    task_id       TEXT    UNIQUE,
    completed_at  INTEGER NOT NULL,
    embedded      TEXT    NOT NULL DEFAULT '[]',
    superseded_by INTEGER REFERENCES variants (variant_id) ON DELETE SET NULL,
    adopted       INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_variants_item ON variants (item_id);

CREATE TABLE files (
    file_id         INTEGER PRIMARY KEY,
    root_id         INTEGER NOT NULL REFERENCES roots (root_id),
    rel_path        TEXT    NOT NULL,
    role            TEXT    NOT NULL,
    size            INTEGER NOT NULL,
    mtime           INTEGER NOT NULL,
    quick_hash      TEXT,
    full_hash       TEXT,
    state           TEXT    NOT NULL,
    last_checked_at INTEGER,
    UNIQUE (root_id, rel_path)
);
CREATE INDEX idx_files_size ON files (size);

CREATE TABLE file_links (
    file_id    INTEGER NOT NULL REFERENCES files (file_id) ON DELETE CASCADE,
    variant_id INTEGER REFERENCES variants (variant_id) ON DELETE CASCADE,
    group_id   INTEGER REFERENCES groups (group_id) ON DELETE CASCADE,
    CHECK ((variant_id IS NULL) <> (group_id IS NULL))
);
CREATE UNIQUE INDEX idx_links_variant ON file_links (variant_id, file_id) WHERE variant_id IS NOT NULL;
CREATE UNIQUE INDEX idx_links_group   ON file_links (group_id, file_id) WHERE group_id IS NOT NULL;
CREATE INDEX idx_links_file ON file_links (file_id);

CREATE TABLE reservations (
    task_id    TEXT    PRIMARY KEY,
    source_key TEXT    NOT NULL,
    dir        TEXT    NOT NULL,
    stem       TEXT    NOT NULL,
    suffixes   TEXT    NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX idx_reservations_dir ON reservations (dir, stem);
";

/// `library.db` 的定义。
pub const SPEC: DbSpec = DbSpec {
    name: DB_NAME,
    migrations: &[V1],
    backup_before_migrate: true,
};
