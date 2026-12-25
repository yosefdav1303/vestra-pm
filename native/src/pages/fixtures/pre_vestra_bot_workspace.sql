-- Pre-Vestra-Bot workspace fixture.
-- Schema dumped from a database created by vestra-core on feat/react-migration @1b7e3e64 (schema version 22).
CREATE TABLE canvas_items (
                         id INTEGER PRIMARY KEY AUTOINCREMENT,
                         kind TEXT NOT NULL DEFAULT 'sticky',
                         x REAL NOT NULL DEFAULT 0,
                         y REAL NOT NULL DEFAULT 0,
                         w REAL NOT NULL DEFAULT 170,
                         h REAL NOT NULL DEFAULT 0,
                         text TEXT NOT NULL DEFAULT '',
                         color TEXT NOT NULL DEFAULT 'amber',
                         from_id INTEGER REFERENCES canvas_items(id) ON DELETE CASCADE,
                         to_id INTEGER REFERENCES canvas_items(id) ON DELETE CASCADE,
                         updated_at INTEGER NOT NULL
                     , canvas_id INTEGER NOT NULL DEFAULT 1);
CREATE TABLE canvases (
                         id INTEGER PRIMARY KEY AUTOINCREMENT,
                         name TEXT NOT NULL,
                         created_at INTEGER NOT NULL
                     );
CREATE TABLE checklist_tasks (
                     note_id INTEGER NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
                     item TEXT NOT NULL,
                     occurrence INTEGER NOT NULL,
                     task_id INTEGER NOT NULL UNIQUE REFERENCES tasks(id) ON DELETE CASCADE,
                     PRIMARY KEY(note_id, item, occurrence)
                 );
CREATE TABLE file_assets (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     name TEXT NOT NULL,
                     relative_path TEXT NOT NULL UNIQUE,
                     mime_type TEXT NOT NULL DEFAULT '',
                     size_bytes INTEGER NOT NULL DEFAULT 0,
                     folder TEXT NOT NULL DEFAULT 'Files',
                     preview_status TEXT NOT NULL DEFAULT 'unsupported',
                     index_status TEXT NOT NULL DEFAULT 'queued',
                     availability TEXT NOT NULL DEFAULT 'available',
                     created_at INTEGER NOT NULL,
                     updated_at INTEGER NOT NULL
                 , project_id INTEGER, sprint_id INTEGER, external_path TEXT NOT NULL DEFAULT '');
CREATE TABLE file_imports (
                     source_hash BLOB NOT NULL,
                     project_key INTEGER NOT NULL,
                     file_id INTEGER NOT NULL REFERENCES file_assets(id) ON DELETE CASCADE,
                     PRIMARY KEY(source_hash, project_key)
                 );
CREATE TABLE focus_sessions (
                         id INTEGER PRIMARY KEY AUTOINCREMENT,
                         task_id INTEGER REFERENCES tasks(id) ON DELETE SET NULL,
                         started_at INTEGER NOT NULL,
                         seconds INTEGER NOT NULL
                     );
CREATE TABLE meeting_outputs (
                    source_id INTEGER NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
                    kind TEXT NOT NULL,
                    digest BLOB NOT NULL,
                    note_id INTEGER NOT NULL UNIQUE REFERENCES notes(id) ON DELETE CASCADE,
                    created_at INTEGER NOT NULL,
                    PRIMARY KEY(source_id, kind, digest)
                 );
CREATE TABLE meeting_tasks (
                    note_id INTEGER NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
                    item TEXT NOT NULL,
                    task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
                    PRIMARY KEY(note_id, item)
                 );
CREATE TABLE note_versions (
                         id INTEGER PRIMARY KEY AUTOINCREMENT,
                         note_id INTEGER NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
                         title TEXT NOT NULL,
                         folder TEXT NOT NULL,
                         tags TEXT NOT NULL,
                         body TEXT NOT NULL,
                         created_at INTEGER NOT NULL
                     );
CREATE TABLE notes (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     title TEXT NOT NULL,
                     folder TEXT NOT NULL DEFAULT 'Inbox',
                     tags TEXT NOT NULL DEFAULT '',
                     body TEXT NOT NULL,
                     updated_at INTEGER NOT NULL
                 , parent_id INTEGER, favorite INTEGER NOT NULL DEFAULT 0, deleted_at INTEGER, project_id INTEGER);
CREATE TABLE projects (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     name TEXT NOT NULL,
                     description TEXT NOT NULL DEFAULT '',
                     status TEXT NOT NULL DEFAULT 'active',
                     created_at INTEGER NOT NULL,
                     updated_at INTEGER NOT NULL
                 , color TEXT NOT NULL DEFAULT '');
CREATE TABLE schema_migrations (
                 version INTEGER PRIMARY KEY,
                 applied_at INTEGER NOT NULL
             );
CREATE TABLE settings (
                     key TEXT PRIMARY KEY,
                     value TEXT NOT NULL,
                     updated_at INTEGER NOT NULL
                 );
CREATE TABLE sprints (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL,
                     name TEXT NOT NULL,
                     goal TEXT NOT NULL DEFAULT '',
                     status TEXT NOT NULL DEFAULT 'planned',
                     starts_at INTEGER,
                     ends_at INTEGER,
                     created_at INTEGER NOT NULL,
                     updated_at INTEGER NOT NULL
                 );
CREATE TABLE task_comments (
                         id INTEGER PRIMARY KEY AUTOINCREMENT,
                         task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
                         body TEXT NOT NULL,
                         kind TEXT NOT NULL DEFAULT 'comment',
                         created_at INTEGER NOT NULL
                     );
CREATE TABLE task_files (
                     task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
                     file_id INTEGER NOT NULL REFERENCES file_assets(id) ON DELETE CASCADE,
                     PRIMARY KEY(task_id, file_id)
                 );
CREATE TABLE tasks (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     title TEXT NOT NULL,
                     description TEXT NOT NULL DEFAULT '',
                     status TEXT NOT NULL DEFAULT 'backlog',
                     priority TEXT NOT NULL DEFAULT 'medium',
                     project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL,
                     sprint_id INTEGER REFERENCES sprints(id) ON DELETE SET NULL,
                     source_note_id INTEGER REFERENCES notes(id) ON DELETE SET NULL,
                     needs_triage INTEGER NOT NULL DEFAULT 1,
                     created_at INTEGER NOT NULL,
                     updated_at INTEGER NOT NULL,
                     completed_at INTEGER
                 , dismissed_at INTEGER, due_date INTEGER, owner TEXT NOT NULL DEFAULT '', estimate TEXT NOT NULL DEFAULT '', requirement TEXT NOT NULL DEFAULT '', start_date INTEGER, parent_id INTEGER REFERENCES tasks(id) ON DELETE SET NULL, recurrence TEXT NOT NULL DEFAULT '', depends_on TEXT NOT NULL DEFAULT '', custom_fields TEXT NOT NULL DEFAULT '{}', recurring_parent_id INTEGER REFERENCES tasks(id) ON DELETE SET NULL, recurrence_anchor INTEGER, deleted_at INTEGER, duration_minutes INTEGER);
CREATE TABLE work_blocks (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
                     starts_at INTEGER NOT NULL,
                     ends_at INTEGER NOT NULL CHECK(ends_at > starts_at),
                     remind INTEGER NOT NULL DEFAULT 0
                 );
CREATE TABLE workspace_meta (
                     key TEXT PRIMARY KEY,
                     value TEXT NOT NULL
                 );
CREATE INDEX idx_canvas_items_canvas_id ON canvas_items(canvas_id);
CREATE INDEX idx_canvas_items_updated_at ON canvas_items(updated_at DESC);
CREATE INDEX idx_files_updated_at ON file_assets(updated_at DESC);
CREATE INDEX idx_focus_sessions_started_at ON focus_sessions(started_at DESC);
CREATE INDEX idx_meeting_task ON meeting_tasks(task_id);
CREATE INDEX idx_note_versions_note ON note_versions(note_id, created_at DESC);
CREATE INDEX idx_notes_parent_id ON notes(parent_id);
CREATE INDEX idx_notes_updated_at ON notes(updated_at DESC);
CREATE INDEX idx_task_comments_task ON task_comments(task_id, created_at);
CREATE INDEX idx_task_files_asset ON task_files(file_id);
CREATE INDEX idx_tasks_parent_id ON tasks(parent_id);
CREATE INDEX idx_tasks_recurring_parent ON tasks(recurring_parent_id);
CREATE UNIQUE INDEX idx_tasks_source_note_unique ON tasks(source_note_id) WHERE source_note_id IS NOT NULL;
CREATE INDEX idx_tasks_updated_at ON tasks(updated_at DESC);
CREATE INDEX idx_work_blocks_time ON work_blocks(starts_at, ends_at);

-- Data: old Vestra chat, Tasks and Notes written before Vestra Bot existed.
INSERT INTO schema_migrations(version,applied_at) VALUES(22,1700000000);
INSERT INTO workspace_meta(key,value) VALUES('workspace_name','Personal workspace');
INSERT INTO projects(id,name,created_at,updated_at) VALUES(1,'Launch',1700000000,1700000000);
INSERT INTO tasks(id,title,description,status,project_id,due_date,created_at,updated_at) VALUES
  (1,'Draft brief','Write the brief','backlog',1,1700200000,1700000000,1700000100),
  (2,'Book venue','','done',1,NULL,1700000000,1700000200),
  (3,'Old task in trash','','backlog',NULL,NULL,1700000000,1700000300);
UPDATE tasks SET deleted_at=1700000400 WHERE id=3;
INSERT INTO notes(id,title,folder,tags,body,updated_at,project_id) VALUES
  (1,'Meeting notes','Inbox','launch','Discussed the launch plan.',1700000100,1),
  (2,'Ideas','Inbox','','Some ideas.',1700000200,NULL);
INSERT INTO settings(key,value,updated_at) VALUES
  ('native.language','en',1700000000),
  ('native.chats','{"folders":["Weekly"],"chats":[{"id":1,"title":"Launch plan","folder":"Weekly","turns":[[true,"Plan the launch"],[false,"Here is a plan."]]},{"id":2,"title":"Greeting","folder":"","turns":[[true,"Hello"],[false,"Hi there."]]}],"archived":[]}',1700000000);
INSERT INTO canvases(id,name,created_at) VALUES(1,'Launch board',1700000000);
INSERT INTO canvas_items(id,kind,x,y,w,h,text,color,from_id,to_id,updated_at,canvas_id) VALUES
  (1,'sticky',40,40,170,80,'Book the venue','amber',NULL,NULL,1700000100,1),
  (2,'sticky',280,40,170,80,'Send the brief','blue',NULL,NULL,1700000200,1),
  (3,'arrow',0,0,0,0,'','amber',1,2,1700000300,1);
