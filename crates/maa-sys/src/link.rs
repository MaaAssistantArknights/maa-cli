#[cfg(feature = "runtime")]
macro_rules! link {
    (
        $(
            $(#[$attr:meta])*
            pub fn $name:ident($($pname:ident: $pty:ty), * $(,)?)$(-> $ret:ty)*;
        )+
    ) => (
        use libloading::{Library, Symbol, AsFilename};

        #[expect(non_snake_case, reason = "FFI functions are named in PascalCase")]
        struct SharedLibrary {
            _handle: Library,
            $(
                $(#[$attr])*
                $name: extern "C" fn($($pname: $pty), *) $(-> $ret)*,
            )+
        }


        impl SharedLibrary {
            pub fn new(path: impl AsFilename) -> Result<Self, libloading::Error> {
                let handle = unsafe { libloading::Library::new(path)? };
                let lib = Self {
                    $(
                        $(#[$attr])*
                        $name: unsafe {
                            let symbol: Symbol<extern "C" fn($($pname: $pty), *) $(-> $ret)*> = handle.get(stringify!($name).as_bytes())?;
                            *symbol
                        },
                    )+
                    // We need to keep the handle alive, even though we don't use it.
                    _handle: handle,
                };
                Ok(lib)
            }

            $(
                $(#[$attr])*
                #[allow(non_snake_case, reason = "FFI functions are named in PascalCase")]
                pub fn $name(&self, $($pname: $pty), *) $(-> $ret)* {
                    (self.$name)($($pname), *)
                }
            )+
        }

        use ::std::sync::OnceLock;

        static SHARED_LIBRARY: OnceLock<SharedLibrary> = OnceLock::new();

        /// Load the shared library of MaaCore from the given path.
        ///
        /// Does nothing if a library is already loaded.
        ///
        /// # Errors
        ///
        /// Returns an error if the shared library or its symbols cannot be loaded.
        pub fn load(path: impl AsFilename) -> Result<(), libloading::Error> {
            if SHARED_LIBRARY.get().is_some() {
                return Ok(());
            }
            let lib = SharedLibrary::new(path)?;
            let _ = SHARED_LIBRARY.set(lib);
            Ok(())
        }

        /// Check if the shared library of MaaCore is loaded.
        pub fn loaded() -> bool {
            SHARED_LIBRARY.get().is_some()
        }

        $(
            /// See the documentation of safe wrapper function for usage.
            ///
            /// # Safety
            ///
            /// This function is unsafe because it calls a function from a shared library.
            ///
            /// # Panics
            ///
            /// This function will panic if the shared library is not loaded.
            $(#[$attr])*
            #[allow(non_snake_case, reason = "FFI functions are named in PascalCase")]
            pub unsafe fn $name($($pname: $pty), *) $(-> $ret)* {
                match SHARED_LIBRARY.get() {
                    Some(lib) => lib.$name($($pname), *),
                    None => panic!("MaaCore is not loaded"),
                }
            }
        )+
    )
}

#[cfg(not(feature = "runtime"))]
#[macro_export]
macro_rules! link {
    (
        $(
            $(#[$attr:meta])*
            pub fn $name:ident($($pname:ident: $pty:ty), * $(,)?)$(-> $ret:ty)*;
        )+
    ) => (
        #[link(name = "MaaCore")]
        unsafe extern "C" {
            $(
                $(#[$attr])*
                pub unsafe fn $name($($pname: $pty), *) $(-> $ret)*;
            )+
        }
    )
}
