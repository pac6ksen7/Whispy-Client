package pl.whispy.start;

import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

import com.google.gson.Gson;
import com.google.gson.reflect.TypeToken;
import net.minecraft.client.Minecraft;
import net.minecraft.network.chat.Component;

/** Teksty w języku gry. Czytane wprost z pliku moda, więc działają też bez Fabric API. */
final class Texts {
    private static final Map<String, Map<String, String>> LOADED = new ConcurrentHashMap<>();

    private Texts() {}

    static Component get(String key) {
        String selected = Minecraft.getInstance().getLanguageManager().getSelected();
        String language = selected.startsWith("pl_") ? "pl_pl" : "en_us";
        return Component.literal(LOADED.computeIfAbsent(language, Texts::load).getOrDefault(key, key));
    }

    private static Map<String, String> load(String language) {
        String path = "/assets/whispy-start/lang/" + language + ".json";
        try (InputStream file = Texts.class.getResourceAsStream(path)) {
            if (file == null) return Map.of();
            return new Gson().fromJson(new InputStreamReader(file, StandardCharsets.UTF_8),
                    new TypeToken<Map<String, String>>() {}.getType());
        } catch (IOException e) {
            WhispyStart.LOG.warn("Nie wczytano {}: {}", path, e.toString());
            return Map.of();
        }
    }
}
