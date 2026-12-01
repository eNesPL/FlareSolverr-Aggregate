FROM python:3.11-slim-bookworm

ENV PYTHONDONTWRITEBYTECODE=1 \
    PYTHONUNBUFFERED=1 \
    PIP_NO_CACHE_DIR=1

RUN apt-get update && apt-get install -y --no-install-recommends \
      ca-certificates \
      git \
      libasound2 \
      libatk1.0-0 \
      libatk-bridge2.0-0 \
      libcups2 \
      libdbus-glib-1-2 \
      libdrm2 \
      libfontconfig1 \
      libfreetype6 \
      libgbm1 \
      libglib2.0-0 \
      libgtk-3-0 \
      libnss3 \
      libpango-1.0-0 \
      libx11-6 \
      libx11-xcb1 \
      libxcomposite1 \
      libxdamage1 \
      libxext6 \
      libxfixes3 \
      libxkbcommon0 \
      libxrandr2 \
      libxrender1 \
      libxss1 \
      libxt6 \
      fonts-liberation \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /opt/cf-solver

# The upstream repository does not currently publish a Docker image.
# Build a thin service image from its maintained source.
RUN git clone --depth 1 https://github.com/North-web-dev/cf-solver.git .
RUN pip install --no-cache-dir -r requirements.txt Flask \
    && camoufox fetch

EXPOSE 8000

CMD ["python", "server.py"]
