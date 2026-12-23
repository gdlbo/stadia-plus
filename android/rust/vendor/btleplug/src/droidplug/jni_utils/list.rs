use jni::{
    Env,
    errors::Result,
    jni_sig, jni_str,
    objects::{JObject, JValue},
};

/// Calls `f` with each element of a `java.util.List`, giving every element a local reference
/// frame of its own.
///
/// Dropping a local reference does not delete it, so a plain loop keeps every element (and
/// whatever is created while handling it) alive until the caller's frame is popped. The lists of a
/// GATT database are as long as the peripheral makes them, and Android releases before 8.0 abort
/// the process when a thread exceeds its local reference limit (512 on Android 7).
pub fn for_each_list_element(
    env: &mut Env<'_>,
    list: &JObject<'_>,
    mut f: impl for<'frame> FnMut(&mut Env<'frame>, JObject<'frame>) -> Result<()>,
) -> Result<()> {
    let size = env
        .call_method(list, jni_str!("size"), jni_sig!("()I"), &[])?
        .i()?;
    for i in 0..size {
        env.with_local_frame(8, |env| {
            let element = env
                .call_method(
                    list,
                    jni_str!("get"),
                    jni_sig!("(I)Ljava/lang/Object;"),
                    &[JValue::from(i)],
                )?
                .l()?;
            f(env, element)
        })?;
    }
    Ok(())
}

