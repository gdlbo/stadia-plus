#![allow(dead_code)]

use super::task::JPollResult;
use ::jni::{
    Env, JavaVM, bind_java_type,
    errors::Result,
    jni_sig, jni_str,
    objects::{Global, JObject},
};
use futures::stream::Stream;
use static_assertions::assert_impl_all;
use std::{
    pin::Pin,
    task::{Context, Poll},
};

bind_java_type! {
    pub JStream => io.github.gedgygedgy.rust.stream.Stream,
}

impl<'local> JStream<'local> {
    pub fn poll_next(
        &self,
        env: &mut Env<'local>,
        waker: &JObject<'local>,
    ) -> Result<JObject<'local>> {
        env.call_method(
            self,
            jni_str!("pollNext"),
            jni_sig!("(Lio/github/gedgygedgy/rust/task/Waker;)Lio/github/gedgygedgy/rust/task/PollResult;"),
            &[waker.into()],
        )?.l()
    }
}

bind_java_type! {
    pub JStreamPoll => io.github.gedgygedgy.rust.stream.StreamPoll,
    methods {
        fn get() -> JObject,
    },
}

pub struct JSendStream {
    internal: Global<JObject<'static>>,
    vm: JavaVM,
    finished: bool,
}

impl JSendStream {
    pub fn new(env: &mut Env, stream: &JStream) -> Result<Self> {
        Ok(Self {
            internal: env.new_global_ref(&**stream)?,
            vm: env.get_java_vm()?,
            finished: false,
        })
    }

    pub fn from_env(env: &mut Env, obj: &JObject) -> Result<Self> {
        Ok(Self {
            internal: env.new_global_ref(obj)?,
            vm: env.get_java_vm()?,
            finished: false,
        })
    }

    fn poll_next_internal(
        &mut self,
        context: &mut Context<'_>,
    ) -> Result<Poll<Option<Result<Global<JObject<'static>>>>>> {
        self.vm.attach_current_thread(|env| {
            let jwaker = super::task::waker(env, context.waker().clone())?;
            let local = env.new_local_ref(self.internal.as_obj())?;
            let jstream = env.cast_local::<JStream>(local)?;
            let result = match jstream.poll_next(env, &jwaker) {
                Ok(result) => result,
                Err(err) => {
                    super::task::close_waker_preserving_exception(env, &jwaker);
                    return Err(err);
                }
            };

            if env.is_same_object(&result, JObject::null())? {
                return Ok(Poll::Pending);
            }

            let poll_result = env.cast_local::<JPollResult>(result)?;
            let stream_poll_obj = poll_result.get(env)?;

            if env.is_same_object(&stream_poll_obj, JObject::null())? {
                self.finished = true;
                return Ok(Poll::Ready(None));
            }

            let stream_poll = env.cast_local::<JStreamPoll>(stream_poll_obj)?;
            let obj = stream_poll.get(env)?;
            Ok(Poll::Ready(Some(Ok(env.new_global_ref(obj)?))))
        })
    }
}

impl Drop for JSendStream {
    fn drop(&mut self) {
        if self.finished {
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

impl ::std::ops::Deref for JSendStream {
    type Target = Global<JObject<'static>>;

    fn deref(&self) -> &Self::Target {
        &self.internal
    }
}

impl Stream for JSendStream {
    type Item = Result<Global<JObject<'static>>>;

    fn poll_next(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        match self.poll_next_internal(context) {
            Ok(result) => result,
            Err(err) => Poll::Ready(Some(Err(err))),
        }
    }
}

assert_impl_all!(JSendStream: Send);

