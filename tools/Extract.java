// Prints what Mojang's data generator doesn't tell: which registries clients are told about and how entity metadata is
// numbered. Only names come out. tools/extract.py runs it once per version.
import java.lang.reflect.*;
import java.util.*;

public class Extract {
  static Class<?> type(String... names) throws Exception {
    for (String n : names) try { return Class.forName("net.minecraft." + n); } catch (ClassNotFoundException e) { }
    throw new ClassNotFoundException(names[0]);
  }
  static Object call(Object on, Class<?> c, String... names) throws Exception {
    for (String n : names) try { Method m = c.getMethod(n); m.setAccessible(true); return m.invoke(on); } catch (NoSuchMethodException e) { }
    throw new NoSuchMethodException(names[0]);
  }
  static String path(Object key) { String s = key.toString(); return s.startsWith("minecraft:") ? s.substring(10) : s; }

  public static void main(String[] a) throws Exception {
    var out = System.out;
    type("SharedConstants").getMethod("tryDetectVersion").invoke(null);
    type("server.Bootstrap").getMethod("bootStrap").invoke(null);
    Class<?> loader = type("resources.RegistryDataLoader");
    Class<?> resourceKey = type("resources.ResourceKey");
    var line = new StringJoiner(" ", "synced: ", "");
    for (Object d : (List<?>) loader.getField("SYNCHRONIZED_REGISTRIES").get(null))
      line.add(path(call(call(d, d.getClass(), "key"), resourceKey, "identifier", "location")));
    out.println(line);

    Class<?> serializers = type("network.syncher.EntityDataSerializers"), accessor = type("network.syncher.EntityDataAccessor");
    Class<?> serializer = type("network.syncher.EntityDataSerializer");
    Method number = serializers.getMethod("getSerializedId", serializer);
    var names = new TreeMap<Integer, String>();
    for (Field f : serializers.getDeclaredFields())
      if (serializer.isAssignableFrom(f.getType()) && Modifier.isStatic(f.getModifiers())) {
        f.setAccessible(true);
        int id = (int) number.invoke(null, f.get(null));
        if (id >= 0) names.put(id, f.getName().toLowerCase(Locale.ROOT));
      }
    out.println("registry/serializer: " + String.join(" ", names.values()));

    Class<?> entityType = type("world.entity.EntityType"), builtIn = type("core.registries.BuiltInRegistries"), registry = type("core.Registry");
    Object entities = builtIn.getField("ENTITY_TYPE").get(null);
    Method getKey = registry.getMethod("getKey", Object.class);
    var classes = new LinkedHashMap<Class<?>, List<String>>();
    var kinds = new StringJoiner(" ", "entities: ", "");
    for (Field f : type("world.entity.EntityTypes", "world.entity.EntityType").getDeclaredFields()) {
      if (!Modifier.isStatic(f.getModifiers()) || f.getType() != entityType || !(f.getGenericType() instanceof ParameterizedType p)) continue;
      f.setAccessible(true);
      Type t = p.getActualTypeArguments()[0];
      if (t instanceof ParameterizedType q) t = q.getRawType();
      if (!(t instanceof Class<?> c)) continue;
      kinds.add(path(getKey.invoke(entities, f.get(null))) + "=" + c.getSimpleName());
      var chain = new ArrayDeque<Class<?>>();
      for (Class<?> k = c; k != null && k != Object.class; k = k.getSuperclass()) chain.push(k);
      for (Class<?> k : chain) {
        if (classes.containsKey(k)) continue;
        var fields = new TreeMap<Integer, String>();
        for (Field g : k.getDeclaredFields())
          if (g.getType() == accessor && Modifier.isStatic(g.getModifiers())) {
            g.setAccessible(true);
            Object v = g.get(null);
            int id = (int) accessor.getMethod("id").invoke(v);
            fields.put(id, g.getName().replaceFirst("^(DATA_ID_|DATA_)", "").toLowerCase(Locale.ROOT) + "=" + names.get(number.invoke(null, accessor.getMethod("serializer").invoke(v))));
          }
        classes.put(k, new ArrayList<>(fields.values()));
      }
    }
    out.println(kinds);
    for (var e : classes.entrySet()) {
      Class<?> up = e.getKey().getSuperclass();
      out.println("class/" + e.getKey().getSimpleName() + ": " + (up == Object.class || up == null ? "-" : up.getSimpleName()) + (e.getValue().isEmpty() ? "" : " ") + String.join(" ", e.getValue()));
    }
    System.exit(0);
  }
}
