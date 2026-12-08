//! The reader's keys and system Back (`canvas/keys.rs`): what `canvas_jni!`
//! defines beside its own, over the same `HOST`.

/// `Native.key`, `Native.namedKey`, `Native.back`, `Native.backProgress`, `Native.open`, `Native.pushLocation`,
/// `Native.visit` and `Native.share`, expanded inside `canvas_jni!`'s module, whose `with`, `string` and `flag` they use.
#[macro_export]
#[doc(hidden)]
macro_rules! canvas_jni_keys {
    () => {
        /// A key typed at the focused field: `code` a Unicode scalar, or 0
        /// with `backspace` set; `'\n'` is Enter.
        #[no_mangle]
        pub unsafe extern "system" fn Java_dev_exact_canvas_Native_key(
            _env: *mut JNIEnv,
            _class: jclass,
            code: jint,
            backspace: jboolean,
        ) {
            let ch = char::from_u32(code as u32).filter(|_| code > 0);
            with(|h| h.key(ch, backspace == JNI_TRUE));
        }

        /// A key, down or up, by the web's `code` and `key`: Tab, arrows
        /// (without Ctrl, Alt or Meta off a TV), or a TV remote's Select
        /// (LLP 1115.001.003 D3).
        #[no_mangle]
        pub unsafe extern "system" fn Java_dev_exact_canvas_Native_namedKey(
            env: *mut JNIEnv,
            _class: jclass,
            code: jstring,
            key: jstring,
            down: jboolean,
            repeat: jboolean,
            shift: jboolean,
        ) {
            let (code, key) = (string(env, code), string(env, key));
            let (down, repeat, shift) = (down == JNI_TRUE, repeat == JNI_TRUE, shift == JNI_TRUE);
            with(|h| h.named_key(&code, &key, down, repeat, shift));
        }

        #[no_mangle]
        pub unsafe extern "system" fn Java_dev_exact_canvas_Native_hostedBack(
            env: *mut JNIEnv,
            class: jclass,
            on: jboolean,
        ) -> jboolean {
            struct BackTarget {
                class: jclass,
                method: $crate::canvas::jni_sys::jmethodID,
            }
            // SAFETY: global class reference and static method ID are valid process-wide.
            unsafe impl Send for BackTarget {}
            unsafe impl Sync for BackTarget {}
            static BACK: std::sync::OnceLock<Option<BackTarget>> = std::sync::OnceLock::new();
            // Both the host and its JNI environment belong to this Java thread.
            thread_local! {
                static READER_ENV: std::cell::Cell<*mut JNIEnv> = const { std::cell::Cell::new(std::ptr::null_mut()) };
            }
            fn notify(words: &[i32]) {
                let env = READER_ENV.get();
                let Some(Some(target)) = BACK.get() else {
                    return;
                };
                unsafe {
                    let layers = ints(env, words);
                    if layers.is_null() {
                        if ((**env).ExceptionCheck.expect("jni"))(env) != 0 {
                            ((**env).ExceptionClear.expect("jni"))(env);
                        }
                        return;
                    }
                    ((**env).CallStaticVoidMethodA.expect("jni"))(
                        env,
                        target.class,
                        target.method,
                        [$crate::canvas::jni_sys::jvalue { l: layers }].as_ptr(),
                    );
                    ((**env).DeleteLocalRef.expect("jni"))(env, layers);
                    if ((**env).ExceptionCheck.expect("jni"))(env) != 0 {
                        ((**env).ExceptionClear.expect("jni"))(env);
                    }
                }
            }
            BACK.get_or_init(|| {
                let method = ((**env).GetStaticMethodID.expect("jni"))(
                    env,
                    class,
                    c"requestBack".as_ptr(),
                    c"([I)V".as_ptr(),
                );
                if method.is_null() {
                    ((**env).ExceptionClear.expect("jni"))(env);
                    return None;
                }
                let global = ((**env).NewGlobalRef.expect("jni"))(env, class);
                if global.is_null() {
                    ((**env).ExceptionClear.expect("jni"))(env);
                    return None;
                }
                Some(BackTarget {
                    class: global,
                    method,
                })
            });
            READER_ENV.set(env);
            flag(with(|h| h.hosted_back((on != 0).then_some(notify))).is_some())
        }

        /// System Back: whether the app took it.
        #[no_mangle]
        pub unsafe extern "system" fn Java_dev_exact_canvas_Native_back(
            _env: *mut JNIEnv,
            _class: jclass,
            kind: jint,
            id: jint,
        ) -> jint {
            with(|h| h.back(kind, id as u32)).unwrap_or(0)
        }

        /// Predictive Back as it goes: whether exact2 previews it
        /// (`CanvasHost::back_progress`).
        #[no_mangle]
        pub unsafe extern "system" fn Java_dev_exact_canvas_Native_backProgress(
            _env: *mut JNIEnv,
            _class: jclass,
            kind: jint,
            id: jint,
            phase: jint,
            progress: jfloat,
            edge: jint,
        ) -> jboolean {
            flag(with(|h| h.back_progress(kind, id as u32, phase, progress, edge)).unwrap_or(false))
        }

        /// A URL given to the running app (`CanvasHost::open`).
        #[no_mangle]
        pub unsafe extern "system" fn Java_dev_exact_canvas_Native_open(
            env: *mut JNIEnv,
            _class: jclass,
            href: jstring,
        ) {
            let href = string(env, href);
            with(|h| h.open(&href));
        }

        /// The location a push's tap opens as it is, `""` for none
        /// (`CanvasHost::push_location`). On the thread that holds the host:
        /// `""` on any other.
        #[no_mangle]
        pub unsafe extern "system" fn Java_dev_exact_canvas_Native_pushLocation(
            env: *mut JNIEnv,
            _class: jclass,
            navigate: jstring,
        ) -> jstring {
            let navigate = string(env, navigate);
            let location = with(|h| h.push_location(&navigate)).unwrap_or_default();
            $crate::canvas::field::java(env, &location)
        }

        /// The visit the stream just handed to the reader shows, or null when
        /// that is what the reader was last told (`CanvasHost::visit`).
        #[no_mangle]
        pub unsafe extern "system" fn Java_dev_exact_canvas_Native_visit(
            env: *mut JNIEnv,
            _class: jclass,
        ) -> jstring {
            match with(|h| h.visit()).flatten() {
                Some(visit) => $crate::canvas::field::java(env, &visit),
                None => std::ptr::null_mut(),
            }
        }

        /// A share given to the running app (`CanvasHost::share`).
        #[no_mangle]
        pub unsafe extern "system" fn Java_dev_exact_canvas_Native_share(
            env: *mut JNIEnv,
            _class: jclass,
            request: jstring,
        ) {
            let request = string(env, request);
            with(|h| h.share(&request));
        }

        /// The first activity's launch URL over a host booted with none
        /// (`CanvasHost::launch`).
        #[no_mangle]
        pub unsafe extern "system" fn Java_dev_exact_canvas_Native_launch(
            env: *mut JNIEnv,
            _class: jclass,
            href: jstring,
        ) {
            let href = string(env, href);
            with(|h| h.launch(&href));
        }

        /// LLP 1039 D11: Android API 31+ IME motion started or late callback installed.
        #[no_mangle]
        pub unsafe extern "system" fn Java_dev_exact_canvas_Native_keyboardMotion(
            _env: *mut JNIEnv,
            _class: jclass,
            window_token: jlong,
            generation: jlong,
            late_install_unknown: jboolean,
        ) {
            with(|h| {
                h.keyboard_motion(
                    window_token.max(0) as u64,
                    generation.max(0) as u64,
                    late_install_unknown == JNI_TRUE,
                )
            });
        }

        /// LLP 1039 D11: Android API 31+ resting IME sample queued FIFO behind `Native.window`.
        #[no_mangle]
        pub unsafe extern "system" fn Java_dev_exact_canvas_Native_keyboardResting(
            _env: *mut JNIEnv,
            _class: jclass,
            window_token: jlong,
            generation: jlong,
            ime_bottom_px: jint,
            seed_silent: jboolean,
        ) {
            with(|h| {
                h.keyboard_resting(
                    window_token.max(0) as u64,
                    generation.max(0) as u64,
                    ime_bottom_px,
                    seed_silent == JNI_TRUE,
                )
            });
        }

        /// LLP 1039 D11: resting status snapshot for Android `AgentDrive` `await keyboard` waiters.
        #[no_mangle]
        pub unsafe extern "system" fn Java_dev_exact_canvas_Native_keyboardWaitStatus(
            env: *mut JNIEnv,
            _class: jclass,
        ) -> jintArray {
            let words = with(|h| h.keyboard_wait_status()).unwrap_or([0, 0, 0, 0, 0]);
            ints(env, &words)
        }

        /// That activity's share (`CanvasHost::launch_share`).
        #[no_mangle]
        pub unsafe extern "system" fn Java_dev_exact_canvas_Native_launchShare(
            env: *mut JNIEnv,
            _class: jclass,
            request: jstring,
        ) {
            let request = string(env, request);
            with(|h| h.launch_share(&request));
        }
    };
}
