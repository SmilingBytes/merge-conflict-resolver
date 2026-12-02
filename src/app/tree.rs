//! The conflicted files as a directory tree, for the sidebar.

/// One line of the file tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeRow {
    /// A directory; chains of single-child directories are folded into one
    /// row (`src/app`).
    Dir { depth: usize, name: String },
    /// A file, by its index into [`crate::app::App::files`].
    File {
        depth: usize,
        index: usize,
        name: String,
    },
}

/// Lay out `paths` as a tree. `paths` must be sorted, so files under one
/// directory are adjacent and the rows list files in index order.
pub fn build<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<TreeRow> {
    let files: Vec<(usize, Vec<&str>)> = paths
        .into_iter()
        .map(|path| path.split('/').collect())
        .enumerate()
        .collect();
    let mut rows = Vec::new();
    add(&mut rows, &files, 0);
    rows
}

fn add(rows: &mut Vec<TreeRow>, files: &[(usize, Vec<&str>)], depth: usize) {
    let mut i = 0;
    while i < files.len() {
        let (index, parts) = &files[i];
        if parts.len() == 1 {
            rows.push(TreeRow::File {
                depth,
                index: *index,
                name: parts[0].to_owned(),
            });
            i += 1;
            continue;
        }
        let head = parts[0];
        let end = i + files[i..]
            .iter()
            .take_while(|(_, p)| p.len() > 1 && p[0] == head)
            .count();
        let mut name = head.to_owned();
        let mut group: Vec<(usize, Vec<&str>)> = files[i..end]
            .iter()
            .map(|(index, p)| (*index, p[1..].to_vec()))
            .collect();
        // Fold directories that hold nothing but one subdirectory.
        while group
            .iter()
            .all(|(_, p)| p.len() > 1 && p[0] == group[0].1[0])
        {
            name = format!("{name}/{}", group[0].1[0]);
            for (_, p) in &mut group {
                p.remove(0);
            }
        }
        rows.push(TreeRow::Dir { depth, name });
        add(rows, &group, depth + 1);
        i = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(depth: usize, name: &str) -> TreeRow {
        TreeRow::Dir {
            depth,
            name: name.to_owned(),
        }
    }

    fn file(depth: usize, index: usize, name: &str) -> TreeRow {
        TreeRow::File {
            depth,
            index,
            name: name.to_owned(),
        }
    }

    #[test]
    fn nests_directories_and_folds_single_child_chains() {
        let rows = build([
            "README.md",
            "src/app/mod.rs",
            "src/app/view.rs",
            "src/lib.rs",
            "tests/deep/er/a.rs",
        ]);
        assert_eq!(
            rows,
            vec![
                file(0, 0, "README.md"),
                dir(0, "src"),
                dir(1, "app"),
                file(2, 1, "mod.rs"),
                file(2, 2, "view.rs"),
                file(1, 3, "lib.rs"),
                dir(0, "tests/deep/er"),
                file(1, 4, "a.rs"),
            ]
        );
    }
}
