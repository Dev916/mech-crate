# Production mode: build, then run
.PHONY: prod _prod

prod: ## Build and run in production mode (s="[service ...]" for a subset)
	@$(MAKE) _prod service="$(call get_service_optional)"

_prod:
	@./scripts/prod.sh "$(service)"
