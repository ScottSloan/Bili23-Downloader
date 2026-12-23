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

/// v2（P6，媒体库 L2）：
///
/// - 条目与组的元数据快照（封面、UP 主等）；列表与排序要用的字段单独成列，完整快照存在 `item_meta`；
/// - `items.primary_group`：条目在海报墙上归入的组（合集优先于多P稿件）；
/// - `items.status`：条目的汇总状态，`NULL` 表示要重新计算。文件状态、变体、关联变化时由触发器置空，
///   查询作品时补算（[`crate::works`]），所以写入方不需要各自维护它；
/// - `media_info`：ffprobe 读出的媒体信息，按大小与修改时间判断是否过期；
/// - 课程此前错误地登记在番剧的组键下（`bili:pgc:season:`），移到自己的组。
const V2: &str = r"
ALTER TABLE groups ADD COLUMN cover        TEXT    NOT NULL DEFAULT '';
ALTER TABLE groups ADD COLUMN uploader     TEXT    NOT NULL DEFAULT '';
ALTER TABLE groups ADD COLUMN uploader_uid INTEGER NOT NULL DEFAULT 0;
ALTER TABLE groups ADD COLUMN pubtime      INTEGER NOT NULL DEFAULT 0;
ALTER TABLE groups ADD COLUMN meta         TEXT;

ALTER TABLE items ADD COLUMN cover         TEXT    NOT NULL DEFAULT '';
ALTER TABLE items ADD COLUMN uploader      TEXT    NOT NULL DEFAULT '';
ALTER TABLE items ADD COLUMN uploader_uid  INTEGER NOT NULL DEFAULT 0;
ALTER TABLE items ADD COLUMN pubtime       INTEGER NOT NULL DEFAULT 0;
ALTER TABLE items ADD COLUMN duration      INTEGER NOT NULL DEFAULT 0;
ALTER TABLE items ADD COLUMN sort_no       INTEGER NOT NULL DEFAULT 0;
ALTER TABLE items ADD COLUMN status        TEXT;
ALTER TABLE items ADD COLUMN primary_group INTEGER REFERENCES groups (group_id) ON DELETE SET NULL;
CREATE INDEX idx_items_group ON items (primary_group);
CREATE INDEX idx_items_stale ON items (rid) WHERE status IS NULL;

CREATE TABLE item_meta (
    item_id    TEXT    PRIMARY KEY REFERENCES items (item_id) ON DELETE CASCADE,
    meta       TEXT    NOT NULL,
    updated_at INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TABLE media_info (
    file_id   INTEGER PRIMARY KEY REFERENCES files (file_id) ON DELETE CASCADE,
    size      INTEGER NOT NULL,
    mtime     INTEGER NOT NULL,
    info      TEXT    NOT NULL,
    probed_at INTEGER NOT NULL
);

CREATE TABLE course_moves AS
    SELECT i.item_id, ig.group_id AS old_id, g.title,
           CASE i.content_kind
               WHEN 'cheese' THEN 'bili:cheese:season:' || substr(g.group_key, 17)
               ELSE 'bili:lesson:course:' ||
                    substr(i.source_key, 13, instr(substr(i.source_key, 13), ':') - 1)
           END AS new_key
    FROM items i
    JOIN item_groups ig ON ig.item_id = i.item_id
    JOIN groups g ON g.group_id = ig.group_id
    WHERE i.content_kind IN ('cheese', 'lesson') AND g.group_key LIKE 'bili:pgc:season:%';
INSERT OR IGNORE INTO groups (group_key, title) SELECT new_key, title FROM course_moves;
INSERT OR IGNORE INTO item_groups (item_id, group_id)
    SELECT m.item_id, g.group_id FROM course_moves m JOIN groups g ON g.group_key = m.new_key;
INSERT OR IGNORE INTO file_links (file_id, group_id)
    SELECT DISTINCT l.file_id, g.group_id
    FROM course_moves m
    JOIN groups g ON g.group_key = m.new_key
    JOIN file_links l ON l.group_id = m.old_id;
DELETE FROM item_groups
    WHERE EXISTS (SELECT 1 FROM course_moves m
                  WHERE m.item_id = item_groups.item_id AND m.old_id = item_groups.group_id);
DELETE FROM groups
    WHERE group_id IN (SELECT old_id FROM course_moves)
      AND group_id NOT IN (SELECT group_id FROM item_groups);
DROP TABLE course_moves;

UPDATE items SET primary_group =
    (SELECT MIN(ig.group_id) FROM item_groups ig WHERE ig.item_id = items.item_id);

CREATE TRIGGER stale_file_state AFTER UPDATE OF state ON files WHEN OLD.state <> NEW.state
BEGIN
    UPDATE items SET status = NULL WHERE item_id IN (
        SELECT v.item_id FROM file_links l JOIN variants v ON v.variant_id = l.variant_id
        WHERE l.file_id = NEW.file_id);
END;
CREATE TRIGGER stale_link_added AFTER INSERT ON file_links WHEN NEW.variant_id IS NOT NULL
BEGIN
    UPDATE items SET status = NULL
    WHERE item_id = (SELECT item_id FROM variants WHERE variant_id = NEW.variant_id);
END;
CREATE TRIGGER stale_link_removed AFTER DELETE ON file_links WHEN OLD.variant_id IS NOT NULL
BEGIN
    UPDATE items SET status = NULL
    WHERE item_id = (SELECT item_id FROM variants WHERE variant_id = OLD.variant_id);
END;
CREATE TRIGGER stale_variant_added AFTER INSERT ON variants
BEGIN
    UPDATE items SET status = NULL WHERE item_id = NEW.item_id;
END;
CREATE TRIGGER stale_variant_removed AFTER DELETE ON variants
BEGIN
    UPDATE items SET status = NULL WHERE item_id = OLD.item_id;
END;
";

/// v3（P6）：`files.written_hash` 是本程序写出 NFO、JSON 时内容的快速哈希。刷新元数据时，只有内容仍与它一致的
/// 才重写；用户改过（包括在媒体库里确认过修改）的、收编进来的都不动。
const V3: &str = r"
ALTER TABLE files ADD COLUMN written_hash TEXT;
UPDATE files SET written_hash = quick_hash
WHERE role IN ('nfo', 'info_json', 'tvshow_nfo') AND state <> 'changed'
  AND file_id NOT IN (SELECT l.file_id FROM file_links l
                      JOIN variants v ON v.variant_id = l.variant_id WHERE v.adopted = 1);
";

/// `library.db` 的定义。
pub const SPEC: DbSpec = DbSpec {
    name: DB_NAME,
    migrations: &[V1, V2, V3],
    backup_before_migrate: true,
};
