use jni::{Env, errors::Result, objects::JByteArray, sys::jbyte};
use std::slice;

pub fn slice_to_byte_array<'local>(
    env: &mut Env<'local>,
    slice: &[u8],
) -> Result<JByteArray<'local>> {
    let obj = env.new_byte_array(slice.len())?;
    let slice = unsafe { &*(slice as *const [u8] as *const [jbyte]) };
    obj.set_region(env, 0, slice)?;
    Ok(obj)
}

pub fn byte_array_to_vec(env: &Env, array: &JByteArray) -> Result<Vec<u8>> {
    let size = array.len(env)?;
    let mut result = Vec::with_capacity(size);
    unsafe {
        let result_slice = slice::from_raw_parts_mut(result.as_mut_ptr() as *mut jbyte, size);
        array.get_region(env, 0, result_slice)?;
        result.set_len(size);
    }
    Ok(result)
}

