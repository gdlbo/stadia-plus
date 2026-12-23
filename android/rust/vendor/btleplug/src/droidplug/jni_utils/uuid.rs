use jni::{Env, bind_java_type, errors::Result, sys::jlong};
use uuid::Uuid;

bind_java_type! {
    pub JUuid => java.util.UUID,
    constructors {
        fn with_bits(most_significant_bits: jlong, least_significant_bits: jlong),
    },
    methods {
        fn get_least_significant_bits() -> jlong,
        fn get_most_significant_bits() -> jlong,
    },
}

impl JUuid<'_> {
    pub fn new<'local>(env: &mut Env<'local>, uuid: Uuid) -> Result<JUuid<'local>> {
        let val = uuid.as_u128();
        let least = (val & 0xFFFFFFFFFFFFFFFF) as jlong;
        let most = ((val >> 64) & 0xFFFFFFFFFFFFFFFF) as jlong;
        JUuid::with_bits(env, most, least)
    }
}

impl<'local> JUuid<'local> {
    pub fn as_uuid(&self, env: &mut Env<'local>) -> Result<Uuid> {
        let least = self.get_least_significant_bits(env)? as u64;
        let most = self.get_most_significant_bits(env)? as u64;
        let val = ((most as u128) << 64) | (least as u128);
        Ok(Uuid::from_u128(val))
    }
}

