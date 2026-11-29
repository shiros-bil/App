# Данные дорог и населённых пунктов (OSM через Overture Maps)

Игра не ходит в интернет: всё лежит в `geo/src/main/assets/`:

- `roads.bin` — дороги OSM (motorway, trunk, primary, secondary) и железные дороги по всему миру,
  тайлы 2°×2°, каждый сжат deflate; ядро читает тайлы прямо из APK по мере приближения.
- `places.bin` — города, посёлки и деревни OSM (city/town/village) с названиями (русское, если есть).
- `roadgrid.bin` — дорожная сетка 1024×512 для передвижения дивизий: лучший класс дороги в клетке
  и точка на этой дороге.

Дома и мелкие улицы в игру не входят.

## Как пересобрать

Источник — Overture Maps (данные OpenStreetMap, лицензия ODbL), релиз указан в `ext_roads.py`.

```
pip install pyarrow shapely numpy unidecode
python3 ext_roads.py 6          # ov/seg/*.npz: дороги и ЖД, упрощённые до ~30 м
python3 ext_places.py           # ov/places.pkl
python3 pack_roads.py ov/seg out
python3 pack_places.py out
cp out/*.bin ../../src/main/assets/
```

Формат файлов: заголовок `RDS1`/`PLC1`, u16 180, u16 90, u32 Q (2048 единиц на единицу карты),
таблица (u32 смещение, u32 длина) на каждый тайл, затем блоки raw deflate. Внутри тайла дорог — по классам
4,3,2,1,6: число линий, затем для каждой линии число точек и zigzag-varint дельты (первая точка — от конца
предыдущей линии того же класса, в начале — от угла тайла). Внутри тайла посёлков: число, затем
varint x, varint y (от угла тайла), тип (0 город, 1 town, 2 деревня), log2(население)·8, длина и имя UTF-8.
