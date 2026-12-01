# GeoPolit: устройство

Игра без WebView: ядро на Rust (`geo/native`, библиотека `libgeopolit.so` через JNI), интерфейс на Kotlin + Android Views.

## Rust (`geo/native/src`)
- `world.rs`, `topo.rs` — загрузка карты (TopoJSON world_lo/mid/world, вода, моря, страны, города), триангуляция, соседи провинций, растр клеток.
- `render.rs`, `batch.rs`, `labels.rs`, `colors.rs`, `mapcache.rs` — OpenGL ES 3: фон, заливка провинций, зоны оккупации и выделение мирной конференции (шейдер), границы, вода, подписи, дивизии.
- `detail.rs`, `detail_gl.rs` — дороги и дома при сильном приближении; `content.rs`, `content_gl.rs` — скачиваемый рельеф; `globe.rs` — глобус в меню.
- `sim.rs` — состояние игры, экономика, оккупация клетками, сохранение.
- `zones.rs` — текстуры зон оккупации для рендера.
- `divs.rs` — дивизии, маршруты (A*), движение.
- `front.rs` — фронты, планы наступления, покрытие линии, котлы.
- `ai.rs` — ИИ: армии, наступления, дипломатия, мирные договоры между странами и условия игроку.
- `peace.rs` — мирная конференция игрока.
- `app.rs` — кадр, камера, касания, JSON для интерфейса; `lib.rs` — JNI.
- `bin/shot.rs` — десктопный стенд: скрипт команд, скриншоты, замеры (`--features desktop`); `bin/aisim.rs` — прогон войн ИИ без графики.

## Kotlin (`geo/src/main/java/com/geopolit/game`)
`MainActivity.kt` (весь интерфейс), `MapView.kt` (GLSurfaceView и жесты), `Ui.kt` (виджеты), `Native.kt` (JNI), `Saves.kt`, `Content.kt`, `Restart.kt`, `AutoTest.kt` (автотест в эмуляторе CI).

## Сборка и проверки
CI (`.github/workflows/build.yml`): cargo-ndk → `jniLibs`, Gradle → APK, релиз `build-N`. Тесты ядра: `cargo test` в `geo/native`.
