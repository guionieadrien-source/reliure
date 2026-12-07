export type Status = {
  root: string;
  books: number;
  highlights: number;
  notes: number;
  other_marks: number;
  firmware: string | null;
  schema_ok: boolean;
  schema_problem: string | null;
};

export type Backup = {
  folder: string;
  date: string;
  books_on_kobo: number;
  books_copied: number;
  notes: number;
  highlights: number;
  bookmarks_total: number;
  new_bookmarks: number;
};

export type BooksPlan = { in_backup: number; already_on_kobo: number; to_restore: string[] };
export type NotePreview = { book: string; kind: string; text: string };
export type NotesPlan = {
  in_backup: number;
  already_on_kobo: number;
  to_restore: NotePreview[];
  impossible: number;
  impossible_books: string[];
  schema_ok: boolean;
  schema_problem: string | null;
};

export type LibBook = {
  rel: string;
  title: string;
  size: number;
  on_kobo: boolean | null;
  notes: number;
  read_status: number | null;
  percent: number | null;
  author: string | null;
  folder: string | null;
  added: number | null;
};
export type NoteItem = { kind: string; text: string; annotation: string; date: string };
