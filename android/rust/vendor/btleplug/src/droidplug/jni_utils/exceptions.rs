#![allow(dead_code)]

use jni::{
    Env,
    descriptors::Desc,
    errors::Error,
    jni_sig, jni_str,
    objects::{JClass, JObject, JString, JThrowable},
};
use std::{
    any::Any,
    panic::{UnwindSafe, catch_unwind, resume_unwind},
    sync::MutexGuard,
};

pub(crate) fn throwable_to_string(
    env: &mut Env,
    throwable: &JThrowable,
) -> jni::errors::Result<String> {
    let msg = env
        .call_method(
            throwable,
            jni_str!("toString"),
            jni_sig!("()Ljava/lang/String;"),
            &[],
        )?
        .l()?;
    let jstr = env.cast_local::<JString>(msg)?;
    Ok(String::from(jstr.mutf8_chars(env)?))
}

/// Result from [`try_block`]. This object can be chained into
/// [`catch`](TryCatchResult::catch) calls to catch exceptions.
pub struct TryCatchResult<T> {
    try_result: Result<Result<T, Error>, Error>,
    catch_result: Option<Result<T, Error>>,
}

/// Attempt to execute a block of JNI code. If the code causes an exception
/// to be thrown, it will be stored in the resulting [`TryCatchResult`] for
/// matching with [`catch`](TryCatchResult::catch).
pub fn try_block<T>(
    env: &mut Env,
    block: impl FnOnce(&mut Env) -> Result<T, Error>,
) -> TryCatchResult<T> {
    TryCatchResult {
        try_result: if env.exception_check() {
            Err(Error::JavaException)
        } else {
            Ok(block(env))
        },
        catch_result: None,
    }
}

impl<T> TryCatchResult<T> {
    pub fn catch<'local>(
        self,
        env: &mut Env<'local>,
        class: impl Desc<'local, JClass<'local>>,
        block: impl FnOnce(&mut Env<'local>, JThrowable<'local>) -> Result<T, Error>,
    ) -> Self {
        match (self.try_result, self.catch_result) {
            (Err(e), _) => Self {
                try_result: Err(e),
                catch_result: None,
            },
            (Ok(Ok(r)), _) => Self {
                try_result: Ok(Ok(r)),
                catch_result: None,
            },
            (Ok(Err(e)), Some(r)) => Self {
                try_result: Ok(Err(e)),
                catch_result: Some(r),
            },
            (Ok(Err(Error::JavaException)), None) => {
                let catch_result = (|| {
                    if env.exception_check()
                        && let Some(ex) = env.exception_occurred()
                    {
                        env.exception_clear();
                        if env.is_instance_of(&ex, class)? {
                            return block(env, ex).map(|o| Some(o));
                        }
                        // Rethrow — throw() returns Err(JavaException) on success
                        match env.throw(&ex) {
                            Err(Error::JavaException) => {}
                            Err(e) => return Err(e),
                            Ok(()) => {}
                        }
                    }
                    Ok(None)
                })()
                .transpose();
                Self {
                    try_result: Ok(Err(Error::JavaException)),
                    catch_result,
                }
            }
            (Ok(Err(e)), None) => Self {
                try_result: Ok(Err(e)),
                catch_result: None,
            },
        }
    }

    pub fn result(self) -> Result<T, Error> {
        match (self.try_result, self.catch_result) {
            (Err(e), _) => Err(e),
            (Ok(Ok(r)), _) => Ok(r),
            (Ok(Err(_)), Some(r)) => r,
            (Ok(Err(e)), None) => Err(e),
        }
    }
}

/// Wrapper for [`JObject`]s that implement
/// `io.github.gedgygedgy.rust.panic.PanicException`.
pub struct JPanicException<'a> {
    internal: JThrowable<'a>,
}

impl<'a> JPanicException<'a> {
    pub fn from_env(obj: JThrowable<'a>) -> Self {
        Self { internal: obj }
    }

    pub fn new(env: &mut Env<'a>, any: Box<dyn Any + Send + 'static>) -> Result<Self, Error> {
        let msg = if let Some(s) = any.downcast_ref::<&str>() {
            env.new_string(s)?.into()
        } else if let Some(s) = any.downcast_ref::<String>() {
            env.new_string(s)?.into()
        } else {
            JObject::null()
        };

        let obj = env.new_object(
            jni_str!("io/github/gedgygedgy/rust/panic/PanicException"),
            jni_sig!("(Ljava/lang/String;)V"),
            &[(&msg).into()],
        )?;
        unsafe { env.set_rust_field(&obj, jni_str!("any"), any) }?;
        let throwable = env.cast_local::<JThrowable>(obj)?;
        Ok(Self {
            internal: throwable,
        })
    }

    pub fn get<'b>(
        &self,
        env: &'b mut Env,
    ) -> Result<MutexGuard<'b, Box<dyn Any + Send + 'static>>, Error> {
        unsafe { env.get_rust_field(&self.internal, jni_str!("any")) }
    }

    pub fn take(&self, env: &mut Env) -> Result<Box<dyn Any + Send + 'static>, Error> {
        unsafe { env.take_rust_field(&self.internal, jni_str!("any")) }
    }

    pub fn resume_unwind(&self, env: &mut Env) -> Result<(), Error> {
        resume_unwind(self.take(env)?);
    }
}

impl<'a> From<JPanicException<'a>> for JThrowable<'a> {
    fn from(ex: JPanicException<'a>) -> Self {
        ex.internal
    }
}

impl<'a> ::std::ops::Deref for JPanicException<'a> {
    type Target = JThrowable<'a>;

    fn deref(&self) -> &Self::Target {
        &self.internal
    }
}

/// Wraps a caught panic payload in a
/// `io.github.gedgygedgy.rust.panic.PanicException` and throws it. If a Java
/// exception is already pending, it will be added as a suppressed exception.
pub fn throw_panic(env: &mut Env, panic: Box<dyn Any + Send>) -> Result<(), Error> {
    let old_ex = if env.exception_check() {
        let ex = env.exception_occurred();
        env.exception_clear();
        ex
    } else {
        None
    };
    let ex = JPanicException::new(env, panic)?;

    if let Some(old_ex) = old_ex {
        env.call_method(
            &*ex,
            jni_str!("addSuppressed"),
            jni_sig!("(Ljava/lang/Throwable;)V"),
            &[(&old_ex).into()],
        )?;
    }
    let ex: JThrowable = ex.into();
    // throw() returns Err(JavaException) on success in jni 0.22
    match env.throw(&ex) {
        Err(Error::JavaException) => Ok(()),
        Err(e) => Err(e),
        Ok(()) => Ok(()),
    }
}

/// Calls the given closure. If it panics, catch the unwind, wrap it in a
/// `io.github.gedgygedgy.rust.panic.PanicException`, and throw it.
pub fn throw_unwind<R>(
    env: &mut Env,
    f: impl FnOnce() -> R + UnwindSafe,
) -> Result<R, Result<(), Error>> {
    catch_unwind(f).map_err(|e| throw_panic(env, e))
}

