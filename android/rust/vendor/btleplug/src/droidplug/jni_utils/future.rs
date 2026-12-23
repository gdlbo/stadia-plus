#![allow(dead_code)]

use ::jni::{
    Env, JavaVM, bind_java_type,
    errors::Result,
    jni_sig, jni_str,
    objects::{Global, JObject},
};
use static_assertions::assert_impl_all;
use std::{
    future::Future,
    pin::Pin,
    task::{Context, Poll},
};

bind_java_type! {
    pub JFuture => io.github.gedgygedgy.rust.future.Future,
}

impl<'local> JFuture<'local> {
    pub fn poll(&self, env: &mut Env<'local>, waker: &JObject<'local>) -> Result<JObject<'local>> {
        env.call_method(
            self,
            jni_str!("poll"),
            jni_sig!("(Lio/github/gedgygedgy/rust/task/Waker;)Lio/github/gedgygedgy/rust/task/PollResult;"),
            &[waker.into()],
        )?.l()
    }
}

bind_java_type! {
    pub JFutureException => io.github.gedgygedgy.rust.future.FutureException,
}

pub struct JSendFuture {
    internal: Global<JObject<'static>>,
    vm: JavaVM,
    completed: bool,
}

impl JSendFuture {
    pub fn new(env: &mut Env, future: &JFuture) -> Result<Self> {
        Ok(Self {
            internal: env.new_global_ref(&**future)?,
            vm: env.get_java_vm()?,
            completed: false,
        })
    }

    pub fn from_env(env: &mut Env, obj: &JObject) -> Result<Self> {
        Ok(Self {
            internal: env.new_global_ref(obj)?,
            vm: env.get_java_vm()?,
            completed: false,
        })
    }

    fn poll_internal(
        &mut self,
        context: &mut Context<'_>,
    ) -> Result<Poll<Result<Global<JObject<'static>>>>> {
        self.vm.attach_current_thread(|env| {
            let jwaker = super::task::waker(env, context.waker().clone())?;
            let local = env.new_local_ref(self.internal.as_obj())?;
            let jfuture = env.cast_local::<JFuture>(local)?;
            let result = match jfuture.poll(env, &jwaker) {
                Ok(result) => result,
                Err(err) => {
                    super::task::close_waker_preserving_exception(env, &jwaker);
                    return Err(err);
                }
            };
            Ok(if env.is_same_object(&result, JObject::null())? {
                Poll::Pending
            } else {
                self.completed = true;
                Poll::Ready(Ok(env.new_global_ref(result)?))
            })
        })
    }
}

impl Drop for JSendFuture {
    fn drop(&mut self) {
        if self.completed {
            return;
        }
        let _ = self.vm.attach_current_thread(|env| -> Result<()> {
            env.call_method(
                self.internal.as_obj(),
                jni_str!("cancel"),
                jni_sig!("()V"),
                &[],
            )?;
            Ok(())
        });
    }
}

impl ::std::ops::Deref for JSendFuture {
    type Target = Global<JObject<'static>>;

    fn deref(&self) -> &Self::Target {
        &self.internal
    }
}

impl Future for JSendFuture {
    type Output = Result<Global<JObject<'static>>>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        match self.poll_internal(context) {
            Ok(result) => result,
            Err(err) => Poll::Ready(Err(err)),
        }
    }
}

assert_impl_all!(JSendFuture: Send);

