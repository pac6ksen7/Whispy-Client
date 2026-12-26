package pl.whispy.start;

import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.time.Duration;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

/** Pyta oficjalny serwer Minecrafta, czy zalogowane konto ma grę. */
final class Services {
    private static final String API = "https://api.minecraftservices.com";
    private static final Duration TIMEOUT = Duration.ofSeconds(15);
    private static final HttpClient HTTP = HttpClient.newBuilder().connectTimeout(TIMEOUT).build();

    /** Odpowiedź inna niż 200. Sam kod, bo treść mogłaby zawierać dane konta. */
    static final class StatusException extends RuntimeException {
        private static final long serialVersionUID = 1L;
        final int status;

        StatusException(int status) {
            super("HTTP " + status, null, false, false);
            this.status = status;
        }
    }

    private Services() {}

    /** Pusty wynik oznacza, że konto nie ma gry. Wyjątek oznacza, że tego nie wiadomo. */
    static CompletableFuture<Optional<Verified>> owner(String token) {
        String license = "/entitlements/license?requestId=" + UUID.randomUUID();
        return get(license, token).thenCompose(answer -> {
            if (!ownsGame(answer)) return CompletableFuture.completedFuture(Optional.empty());
            return get("/minecraft/profile", token).thenApply(profile -> Optional.of(
                    new Verified(profile.get("name").getAsString(), uuid(profile.get("id").getAsString()))));
        });
    }

    /** Zakup i Game Pass dają te same nazwy licencji. */
    private static boolean ownsGame(JsonObject license) {
        for (JsonElement item : license.getAsJsonArray("items")) {
            String name = item.getAsJsonObject().get("name").getAsString();
            if (name.equals("game_minecraft") || name.equals("product_minecraft")) return true;
        }
        return false;
    }

    private static CompletableFuture<JsonObject> get(String path, String token) {
        HttpRequest.Builder builder = HttpRequest.newBuilder(URI.create(API + path)).timeout(TIMEOUT);
        try {
            builder.header("Authorization", "Bearer " + token);
        } catch (IllegalArgumentException e) {
            // Opis tego błędu zawiera cały token, więc nie może trafić do dziennika.
            return CompletableFuture.failedFuture(new StatusException(401));
        }
        HttpRequest request = builder.build();
        return HTTP.sendAsync(request, HttpResponse.BodyHandlers.ofString()).thenApply(response -> {
            if (response.statusCode() != 200) throw new StatusException(response.statusCode());
            return JsonParser.parseString(response.body()).getAsJsonObject();
        });
    }

    /** Serwer podaje UUID bez myślników. */
    private static UUID uuid(String plain) {
        return UUID.fromString(plain.replaceFirst("(.{8})(.{4})(.{4})(.{4})(.{12})", "$1-$2-$3-$4-$5"));
    }
}
