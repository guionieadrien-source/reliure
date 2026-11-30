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
