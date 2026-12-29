use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_INVALIDARG, HMODULE, S_FALSE, S_OK,
};
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx, IClassFactory, IClassFactory_Impl};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW,
};
use windows::Win32::UI::Shell::{
    IEnumExplorerCommand, IEnumExplorerCommand_Impl, IExplorerCommand, IExplorerCommand_Impl,
    IShellItemArray, SHStrDupW, SIGDN_FILESYSPATH,
};
use windows::core::{
    BOOL, Error, GUID, HRESULT, IUnknown, Interface, PCWSTR, PWSTR, Ref, Result, implement,
};

pub const CLSID_ARTULS: GUID = GUID::from_u128(0xc9b1190b_c72e_4ba4_9e02_fa7908d8960e);
const CHILD_ID: GUID = GUID::from_u128(0x0b8b5fb3_9e56_4f66_a834_d9b61c15ac12);

fn guarded<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(result) => result,
        Err(_) => Err(E_FAIL.into()),
    }
}

fn selection(items: Ref<IShellItemArray>) -> Result<Vec<PathBuf>> {
    let items = items.as_ref().ok_or_else(|| Error::from(E_INVALIDARG))?;
    let count = unsafe { items.GetCount()? };
    let mut paths = Vec::new();
    for index in 0..count {
        let item = unsafe { items.GetItemAt(index)? };
        let raw = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH)? };
        let value = unsafe { raw.to_string() };
        unsafe { CoTaskMemFree(Some(raw.0.cast())) };
        paths.push(PathBuf::from(value.map_err(|_| Error::from(E_FAIL))?));
    }
    Ok(paths)
}

fn executable() -> Result<PathBuf> {
    let mut module = HMODULE::default();
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(executable as *const () as *const u16),
            &mut module,
        )?
    };
    let mut buffer = vec![0u16; 32768];
    let length = unsafe { GetModuleFileNameW(Some(module), &mut buffer) } as usize;
    if length == 0 || length >= buffer.len() {
        return Err(E_FAIL.into());
    }
    let mut path = PathBuf::from(OsString::from_wide(&buffer[..length]));
    path.set_file_name("artuls.exe");
    Ok(path)
}

#[implement(IExplorerCommand)]
struct Command {
    parent: bool,
}

impl IExplorerCommand_Impl for Command_Impl {
    fn GetTitle(&self, _: Ref<IShellItemArray>) -> Result<PWSTR> {
        guarded(|| {
            let title = if self.parent {
                windows::core::w!("PDF Tools")
            } else {
                windows::core::w!("Kecilkan ukuran")
            };
            unsafe { SHStrDupW(title) }
        })
    }
    fn GetIcon(&self, _: Ref<IShellItemArray>) -> Result<PWSTR> {
        Err(E_FAIL.into())
    }
    fn GetToolTip(&self, _: Ref<IShellItemArray>) -> Result<PWSTR> {
        Err(E_FAIL.into())
    }
    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(if self.parent { CLSID_ARTULS } else { CHILD_ID })
    }
    fn GetState(&self, items: Ref<IShellItemArray>, _: BOOL) -> Result<u32> {
        guarded(|| {
            Ok(
                if selection(items).is_ok_and(|p| crate::is_pdf_selection(&p)) {
                    0
                } else {
                    2
                },
            )
        })
    }
    fn Invoke(&self, items: Ref<IShellItemArray>, _: Ref<IBindCtx>) -> Result<()> {
        guarded(|| {
            if self.parent {
                return Err(E_FAIL.into());
            }
            let paths = selection(items)?;
            if !crate::is_pdf_selection(&paths) {
                return Err(E_INVALIDARG.into());
            }
            let local = std::env::var_os("LOCALAPPDATA").ok_or_else(|| Error::from(E_FAIL))?;
            let directory = PathBuf::from(local).join("PDFTools").join("jobs");
            let exe = executable()?;
            let list =
                crate::jobs::write_job(&paths, &directory).map_err(|_| Error::from(E_FAIL))?;
            crate::jobs::launch(&exe, &list).map_err(|_| Error::from(E_FAIL))
        })
    }
    fn GetFlags(&self) -> Result<u32> {
        Ok(if self.parent { 1 } else { 0 })
    }
    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        guarded(|| {
            if !self.parent {
                return Err(E_FAIL.into());
            }
            Ok(Commands {
                consumed: AtomicBool::new(false),
            }
            .into())
        })
    }
}

#[implement(IEnumExplorerCommand)]
struct Commands {
    consumed: AtomicBool,
}

impl IEnumExplorerCommand_Impl for Commands_Impl {
    fn Next(
        &self,
        count: u32,
        output: *mut Option<IExplorerCommand>,
        fetched: *mut u32,
    ) -> HRESULT {
        match guarded(|| {
            if (count > 0 && output.is_null()) || (count != 1 && fetched.is_null()) {
                return Err(E_INVALIDARG.into());
            }
            let provide = count > 0 && !self.consumed.swap(true, Ordering::SeqCst);
            unsafe {
                if !fetched.is_null() {
                    *fetched = u32::from(provide);
                }
                if provide {
                    output.write(Some(Command { parent: false }.into()));
                }
            }
            Ok(if u32::from(provide) == count {
                S_OK
            } else {
                S_FALSE
            })
        }) {
            Ok(hr) => hr,
            Err(error) => error.code(),
        }
    }
    fn Skip(&self, count: u32) -> Result<()> {
        guarded(|| {
            if count == 0 {
                return Ok(());
            }
            if self.consumed.swap(true, Ordering::SeqCst) || count > 1 {
                return Err(S_FALSE.into());
            }
            Ok(())
        })
    }
    fn Reset(&self) -> Result<()> {
        self.consumed.store(false, Ordering::SeqCst);
        Ok(())
    }
    fn Clone(&self) -> Result<IEnumExplorerCommand> {
        guarded(|| {
            Ok(Commands {
                consumed: AtomicBool::new(self.consumed.load(Ordering::SeqCst)),
            }
            .into())
        })
    }
}

#[implement(IClassFactory)]
struct Factory;
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        iid: *const GUID,
        output: *mut *mut c_void,
    ) -> Result<()> {
        guarded(|| {
            if iid.is_null() || output.is_null() {
                return Err(E_INVALIDARG.into());
            }
            if !outer.is_null() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let object: IUnknown = Command { parent: true }.into();
            unsafe { object.query(iid, output).ok() }
        })
    }
    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    clsid: *const GUID,
    iid: *const GUID,
    output: *mut *mut c_void,
) -> HRESULT {
    match guarded(|| {
        if clsid.is_null() || iid.is_null() || output.is_null() {
            return Err(E_INVALIDARG.into());
        }
        unsafe {
            *output = std::ptr::null_mut();
            if *clsid != CLSID_ARTULS {
                return Err(CLASS_E_CLASSNOTAVAILABLE.into());
            }
        }
        let factory: IClassFactory = Factory.into();
        unsafe { factory.query(iid, output).ok() }
    }) {
        Ok(()) => S_OK,
        Err(error) => error.code(),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::time::{SystemTime, UNIX_EPOCH};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::UI::Shell::{
        IShellItem, SHCreateItemFromParsingName, SHCreateShellItemArrayFromShellItem,
    };

    #[test]
    fn factory_menu_and_unicode_selection() -> std::result::Result<(), Box<dyn std::error::Error>> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        let dir = std::env::temp_dir().join(format!(
            "artuls-com-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("contoh café 日本.pdf");
        std::fs::write(&path, b"test")?;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            let mut raw: *mut c_void = std::ptr::null_mut();
            DllGetClassObject(&CLSID_ARTULS, &IClassFactory::IID, &mut raw).ok()?;
            let factory = IClassFactory::from_raw(raw);
            let menu: IExplorerCommand = factory.CreateInstance(None)?;
            assert_eq!(menu.GetFlags()?, 1);
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None)?;
            let items: IShellItemArray = SHCreateShellItemArrayFromShellItem(&item)?;
            assert_eq!(menu.GetState(&items, false)?, 0);
            let enumerator = menu.EnumSubCommands()?;
            let mut children = [None];
            assert_eq!(enumerator.Next(&mut children, None), S_OK);
            let child = children[0].as_ref().ok_or("Missing submenu")?;
            let text = child.GetTitle(&items)?;
            let title = text.to_string()?;
            CoTaskMemFree(Some(text.0.cast()));
            assert_eq!(title, "Kecilkan ukuran");
            assert_eq!(child.GetState(&items, false)?, 0);
            assert_eq!(enumerator.Next(&mut [None], None), S_FALSE);
        }
        std::fs::remove_dir_all(dir)?;
        unsafe {
            CoUninitialize();
        }
        Ok(())
    }

    #[test]
    #[ignore = "Requires release DLL, release app, and an interactive desktop"]
    fn release_dll_invokes_application() -> std::result::Result<(), Box<dyn std::error::Error>> {
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let dll = std::env::var_os("ARTULS_TEST_DLL").ok_or("Missing DLL path")?;
        let pdf = std::env::var_os("ARTULS_TEST_PDF").ok_or("Missing PDF path")?;
        let dll_wide: Vec<u16> = dll.encode_wide().chain(Some(0)).collect();
        let pdf_wide: Vec<u16> = pdf.encode_wide().chain(Some(0)).collect();
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            {
                let module = LoadLibraryW(PCWSTR(dll_wide.as_ptr()))?;
                let symbol = GetProcAddress(module, windows::core::s!("DllGetClassObject"))
                    .ok_or("Missing COM export")?;
                let get_class: unsafe extern "system" fn(
                    *const GUID,
                    *const GUID,
                    *mut *mut c_void,
                ) -> HRESULT = std::mem::transmute(symbol);
                let mut raw = std::ptr::null_mut();
                get_class(&CLSID_ARTULS, &IClassFactory::IID, &mut raw).ok()?;
                let factory = IClassFactory::from_raw(raw);
                let menu: IExplorerCommand = factory.CreateInstance(None)?;
                let item: IShellItem =
                    SHCreateItemFromParsingName(PCWSTR(pdf_wide.as_ptr()), None)?;
                let items: IShellItemArray = SHCreateShellItemArrayFromShellItem(&item)?;
                let submenu = menu.EnumSubCommands()?;
                let mut commands = [None];
                submenu.Next(&mut commands, None).ok()?;
                commands[0]
                    .as_ref()
                    .ok_or("Missing command")?
                    .Invoke(&items, None)?;
            }
            CoUninitialize();
        }
        Ok(())
    }
}
