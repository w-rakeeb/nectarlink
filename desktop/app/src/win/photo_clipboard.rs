// SPDX-License-Identifier: GPL-3.0-or-later
use super::{CF_DIBV5, CF_HDROP, build_dropfiles_payload, format, global_block};
use std::{path::PathBuf, sync::Mutex};
use windows::{
    Win32::{
        Foundation::{DATA_S_SAMEFORMATETC, DV_E_FORMATETC, E_NOTIMPL, OLE_E_ADVISENOTSUPPORTED, S_OK},
        System::{
            Com::{
                DATADIR_GET, DATADIR_SET, DVASPECT_CONTENT, FORMATETC, IAdviseSink, IDataObject,
                IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
            },
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
            Ole::{
                DROPEFFECT_COPY, DROPEFFECT_MOVE, DROPEFFECT_NONE, OleInitialize, OleSetClipboard,
                OleUninitialize, ReleaseStgMedium,
            },
        },
        UI::Shell::SHCreateStdEnumFmtEtc,
    },
    core::{BOOL, HRESULT, Ref, Result},
};

/// On the Qt thread: keep the staged files alive while Explorer can paste them.
pub fn publish(
    directory: tempfile::TempDir,
    paths: &[PathBuf],
    image: Option<Vec<u8>>,
    on_move: Option<Box<dyn FnOnce() + Send>>,
) -> Result<()> {
    let effect = if on_move.is_some() { DROPEFFECT_MOVE } else { DROPEFFECT_COPY };
    let mut blocks = vec![
        (CF_HDROP, build_dropfiles_payload(paths)),
        (format("Preferred DropEffect"), effect.0.to_le_bytes().to_vec()),
    ];
    if let Some(dib) = image {
        blocks.push((CF_DIBV5, dib));
    }
    let data: IDataObject = PhotoData {
        _directory: directory,
        blocks,
        on_move: Mutex::new(on_move),
        files: paths.to_vec(),
        paste_succeeded: format("Paste Succeeded"),
        performed: format("Performed DropEffect"),
        logical_performed: format("Logical Performed DropEffect"),
    }
    .into();
    // SAFETY: the Qt GUI thread pumps the STA. Qt also holds its OLE initialization
    // for this thread, and this call balances its own initialization.
    unsafe {
        OleInitialize(None)?;
        let installed = OleSetClipboard(&data);
        OleUninitialize();
        installed
    }
}

#[windows::core::implement(IDataObject)]
struct PhotoData {
    _directory: tempfile::TempDir,
    blocks: Vec<(u32, Vec<u8>)>,
    on_move: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    files: Vec<PathBuf>,
    paste_succeeded: u32,
    performed: u32,
    logical_performed: u32,
}

fn file_format(id: u32) -> FORMATETC {
    FORMATETC {
        cfFormat: id as u16,
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
        ..Default::default()
    }
}

impl PhotoData {
    fn data(&self, format: &FORMATETC) -> Option<&[u8]> {
        if format.dwAspect != DVASPECT_CONTENT.0
            || format.tymed & TYMED_HGLOBAL.0 as u32 == 0
            || format.lindex != -1
        {
            return None;
        }
        self.blocks.iter().find(|(id, _)| *id == u32::from(format.cfFormat)).map(|(_, b)| b.as_slice())
    }
}

#[allow(non_snake_case)]
impl IDataObject_Impl for PhotoData_Impl {
    fn GetData(&self, spec: *const FORMATETC) -> Result<STGMEDIUM> {
        // SAFETY: COM provides a live FORMATETC for this call.
        let bytes = unsafe { spec.as_ref() }.and_then(|spec| self.data(spec)).ok_or(DV_E_FORMATETC)?;
        Ok(STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: global_block(bytes)? },
            ..Default::default()
        })
    }

    fn QueryGetData(&self, spec: *const FORMATETC) -> HRESULT {
        if unsafe { spec.as_ref() }.and_then(|spec| self.data(spec)).is_some() {
            S_OK
        } else {
            DV_E_FORMATETC
        }
    }

    fn SetData(&self, spec: *const FORMATETC, medium: *const STGMEDIUM, release: BOOL) -> Result<()> {
        // SAFETY: COM owns the inputs until it transfers medium ownership to us.
        let Some((spec, medium)) = (unsafe { spec.as_ref().zip(medium.as_ref()) }) else {
            return Err(DV_E_FORMATETC.into());
        };
        let format = u32::from(spec.cfFormat);
        let receipt = [self.paste_succeeded, self.performed, self.logical_performed].contains(&format);
        let effect = if receipt && medium.tymed == TYMED_HGLOBAL.0 as u32 {
            unsafe {
                let handle = medium.u.hGlobal;
                if GlobalSize(handle) < size_of::<u32>() {
                    None
                } else {
                    let data = GlobalLock(handle).cast::<u32>();
                    if data.is_null() {
                        None
                    } else {
                        let effect = data.read_unaligned();
                        let _ = GlobalUnlock(handle);
                        Some(effect)
                    }
                }
            }
        } else {
            None
        };
        // Require the Shell result and a complete move of the staged files
        // before touching the phone. A copy or partial paste keeps the originals.
        let reported_move = (format == self.paste_succeeded || format == self.logical_performed)
            && effect == Some(DROPEFFECT_MOVE.0)
            || format == self.performed && effect == Some(DROPEFFECT_NONE.0);
        let moved =
            reported_move && self.files.iter().all(|path| path.try_exists().is_ok_and(|exists| !exists));
        if receipt {
            tracing::debug!(format, ?effect, moved, "Windows reported a Photos paste result");
        }
        if release.as_bool() {
            // ReleaseStgMedium may clear its input; copy the ABI value without taking
            // an additional reference because ownership was already transferred.
            let mut owned = medium.clone();
            unsafe { ReleaseStgMedium(&mut owned) };
        }
        if moved && let Some(done) = self.on_move.lock().unwrap_or_else(|e| e.into_inner()).take() {
            done();
        }
        Ok(())
    }

    fn EnumFormatEtc(&self, direction: u32) -> Result<IEnumFORMATETC> {
        let formats: Vec<_> = if direction == DATADIR_GET.0 as u32 {
            self.blocks.iter().map(|(id, _)| file_format(*id)).collect()
        } else if direction == DATADIR_SET.0 as u32 {
            [self.paste_succeeded, self.performed, self.logical_performed].map(file_format).to_vec()
        } else {
            return Err(E_NOTIMPL.into());
        };
        unsafe { SHCreateStdEnumFmtEtc(&formats) }
    }

    fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, out: *mut FORMATETC) -> HRESULT {
        if let Some(out) = unsafe { out.as_mut() } {
            out.ptd = std::ptr::null_mut();
        }
        DATA_S_SAMEFORMATETC
    }

    fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<IAdviseSink>) -> Result<u32> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn DUnadvise(&self, _: u32) -> Result<()> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    #[test]
    fn cut_callback_requires_a_complete_move_receipt() {
        let directory = tempfile::tempdir().unwrap();
        let first = directory.path().join("first.png");
        let second = directory.path().join("second.png");
        std::fs::write(&first, b"first fixture").unwrap();
        std::fs::write(&second, b"second fixture").unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let callback = Arc::clone(&calls);
        let data: IDataObject = PhotoData {
            _directory: directory,
            blocks: Vec::new(),
            on_move: Mutex::new(Some(Box::new(move || {
                callback.fetch_add(1, Ordering::Relaxed);
            }))),
            files: vec![first.clone(), second.clone()],
            paste_succeeded: 100,
            performed: 101,
            logical_performed: 102,
        }
        .into();
        let report = |format, effect: u32| {
            let medium = STGMEDIUM {
                tymed: TYMED_HGLOBAL.0 as u32,
                u: STGMEDIUM_0 { hGlobal: global_block(&effect.to_le_bytes()).unwrap() },
                ..Default::default()
            };
            // SAFETY: both arguments are live and SetData takes ownership of the medium.
            unsafe { data.SetData(&file_format(format), &medium, true).unwrap() };
        };

        report(100, DROPEFFECT_MOVE.0);
        std::fs::remove_file(first).unwrap();
        report(102, DROPEFFECT_MOVE.0);
        assert_eq!(calls.load(Ordering::Relaxed), 0);

        std::fs::remove_file(second).unwrap();
        report(100, DROPEFFECT_COPY.0);
        report(200, DROPEFFECT_MOVE.0);
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        report(101, DROPEFFECT_NONE.0);
        report(100, DROPEFFECT_MOVE.0);
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
}
