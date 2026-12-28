//! A running executable may be one file of a partially installed package.
//! Only UNPM may validate and recover its journal, never launch code from it.
use std::{fs, io, path::Path};

pub fn check_installation(exe: &Path) -> io::Result<()> {
 let marker = exe.with_file_name(".unpm-transaction");
 // Do not follow links. Even an empty directory or a dangling link must block startup.
 match fs::symlink_metadata(&marker) {
  Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
  result => {
   let message = "更新中または復旧が必要です。更新中は完了を待ってください。中断した場合は単独版 UNPM を開いてください。\nUpdate pending. Wait for it to finish or open standalone UNPM to recover.";
   match result {
    Ok(_) => Err(io::Error::other(message)),
    Err(err) => Err(io::Error::new(err.kind(), format!("{message}\n{err}"))),
   }
  },
 }
}
